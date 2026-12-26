use std::collections::BTreeMap;

use mivia_domain::hold::HoldReason;
use mivia_domain::ids::Timestamp;
use mivia_domain::path::WinPath;
use mivia_ports::ipc::screens::{
    AnalysisView, AttentionSeries, HoldKind, HoldView, NeedsAttention, ReportPartView, ReportView,
};
use mivia_ports::store::AccountScope;
use mivia_ports::time::iso_utc;
use rusqlite::Transaction;
use serde::Deserialize;
use serde_json::json;

use crate::codec::stored_hold;
use crate::folders::{self, FolderRecord};
use crate::read::{self, Read};
use crate::series::{self, Series};

#[derive(Deserialize)]
struct SavedPart {
    series: i64,
    part: i64,
}

pub(crate) fn latest_saved_parts(
    tx: &Transaction<'_>,
    series: &[i64],
) -> Read<BTreeMap<i64, String>> {
    let query = sql!("screens/latest_saved_part");
    let found: Vec<SavedPart> = read::records(tx, query, [json!(series).to_string()])?;
    Ok(found
        .into_iter()
        .map(|saved| (saved.series, saved.part.to_string()))
        .collect())
}

#[derive(Deserialize)]
struct HoldRecord {
    #[serde(deserialize_with = "stored_hold")]
    reason: HoldReason,
    since: Timestamp,
}

pub(crate) fn holds(tx: &Transaction<'_>, scope: AccountScope) -> Read<Vec<HoldView>> {
    let holds: Vec<HoldRecord> = read::records(tx, sql!("screens/holds"), [scope.0.0])?;
    Ok(holds
        .into_iter()
        .map(|hold| HoldView {
            kind: HoldKind::from(hold.reason),
            since: iso_utc(hold.since),
        })
        .collect())
}

#[derive(Deserialize)]
struct ProblemPart {
    id: Option<i64>,
    state: Option<String>,
}

fn series_attention(tx: &Transaction<'_>, record: Series) -> Read<NeedsAttention> {
    let series = AttentionSeries {
        id: record.id.to_string(),
        label: record.label,
    };
    let part: Option<ProblemPart> = read::record(tx, sql!("screens/problem_part"), [record.id])?;
    if let Some(ProblemPart {
        id: Some(id),
        state,
    }) = part
    {
        let part_id = id.to_string();
        return Ok(if state.as_deref() == Some("not_saved") {
            NeedsAttention::ReportNotSaved { series, part_id }
        } else {
            NeedsAttention::ReportFailed { series, part_id }
        });
    }
    if record.reports_stale > 0 {
        return Ok(NeedsAttention::ReportStale { series });
    }
    Ok(NeedsAttention::SeriesProblems {
        first: read::record(tx, sql!("screens/first_problem_image"), [record.id])?,
        series,
        problems: record.problems,
    })
}

const fn is_urgent(item: &NeedsAttention) -> bool {
    matches!(
        item,
        NeedsAttention::FolderNotFound { .. }
            | NeedsAttention::WatchedElsewhere { .. }
            | NeedsAttention::ReportNotSaved { .. }
            | NeedsAttention::ReportFailed { .. }
    )
}

pub(crate) fn attention(
    tx: &Transaction<'_>,
    scope: AccountScope,
) -> Read<(Vec<NeedsAttention>, u32)> {
    let mut items: Vec<NeedsAttention> = folders::records(tx, scope)?
        .into_iter()
        .filter_map(FolderRecord::attention)
        .collect();
    let counted: Option<u32> = read::value(tx, sql!("screens/attention_count"), [scope.0.0])?;
    let folders = u32::try_from(items.len()).unwrap_or(u32::MAX);
    for series in series::list(tx, sql!("screens/attention_series"), [scope.0.0])? {
        items.push(series_attention(tx, series)?);
    }
    items.sort_by_key(|item| !is_urgent(item));
    Ok((items, counted.unwrap_or_default() + folders))
}

#[derive(Deserialize)]
struct AnalysisRecord {
    series: i64,
    key: String,
    model_id: String,
    names: String,
}

pub(crate) fn analyses(
    tx: &Transaction<'_>,
    series: &[i64],
) -> Read<BTreeMap<i64, Vec<AnalysisView>>> {
    let query = sql!("screens/batch_analyses");
    let found: Vec<AnalysisRecord> = read::records(tx, query, [json!(series).to_string()])?;
    let mut by_series: BTreeMap<i64, Vec<AnalysisView>> = BTreeMap::new();
    for analysis in found {
        let view = AnalysisView {
            key: analysis.key,
            model_id: analysis.model_id,
            names: names(&analysis.names),
        };
        by_series.entry(analysis.series).or_default().push(view);
    }
    Ok(by_series)
}

pub(crate) fn analyses_of(tx: &Transaction<'_>, series: i64) -> Read<Vec<AnalysisView>> {
    Ok(analyses(tx, &[series])?.remove(&series).unwrap_or_default())
}

fn names(json: &str) -> BTreeMap<String, String> {
    serde_json::from_str(json).unwrap_or_default()
}

#[derive(Deserialize)]
struct PartRecord {
    id: i64,
    part_no: u32,
    part_count: u32,
    format: String,
    member_from: u32,
    member_to: u32,
    state: String,
    reason: Option<String>,
    file_path: Option<String>,
}

impl From<PartRecord> for ReportPartView {
    fn from(part: PartRecord) -> Self {
        let path = part.file_path.and_then(|path| WinPath::parse(&path).ok());
        Self {
            id: part.id.to_string(),
            part_no: part.part_no,
            part_count: part.part_count,
            format: part.format,
            member_from: part.member_from,
            member_to: part.member_to,
            state: part.state,
            reason: part.reason,
            file_name: path.and_then(|path| path.file_name().map(str::to_owned)),
        }
    }
}

#[derive(Deserialize)]
struct ReportRecord {
    id: i64,
    analysis_key: String,
    state: String,
    stale: bool,
    replaced_by: Option<i64>,
    moved: bool,
}

pub(crate) fn reports(
    tx: &Transaction<'_>,
    scope: AccountScope,
    series: i64,
) -> Read<Vec<ReportView>> {
    let query = sql!("screens/series_reports");
    let reports: Vec<ReportRecord> = read::records(tx, query, [scope.0.0, series])?;
    reports
        .into_iter()
        .map(|report| {
            let query = sql!("screens/report_parts");
            let parts: Vec<PartRecord> = read::records(tx, query, [report.id])?;
            Ok(ReportView {
                id: report.id.to_string(),
                analysis_key: report.analysis_key,
                state: report.state,
                stale: report.stale,
                replaced_by: report.replaced_by.map(|other| other.to_string()),
                moved: report.moved,
                parts: parts.into_iter().map(Into::into).collect(),
            })
        })
        .collect()
}
