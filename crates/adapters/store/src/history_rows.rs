use mivia_domain::history::{SearchTerm, matches};
use mivia_domain::path::WinPath;
use mivia_ports::ipc::history::{HistoryMatch, HistoryRow, MatchKind};
use mivia_ports::ipc::screens::AnalysisView;
use mivia_ports::store::AccountScope;
use rusqlite::Transaction;

use crate::history::{Problems, status_ok};
use crate::read::{self, Read};
use crate::screens;
use crate::series::{self, Series};
use crate::sql::history::Plan;

fn head_accepts(plan: &Plan<'_>, series: &Series, analyses: &[AnalysisView], found: bool) -> bool {
    let problems = Problems {
        images: series.problems.into(),
        reports: series.reports_problem.into(),
        stale_reports: series.reports_stale.into(),
    };
    let model = plan.filter.analysis.as_ref();
    let checks = [
        plan.folder
            .is_none_or(|wanted| series.folder_id == Some(wanted)),
        !plan.filter.manual || series.folder_id.is_none(),
        model.is_none_or(|model| analyses.iter().any(|a| &a.model_id == model)),
        status_ok(plan.filter.status, problems, 1),
        plan.range.is_none_or(|(_, to)| series.opened_at.0 <= to),
        found,
    ];
    checks.into_iter().all(|check| check)
}

pub(crate) fn rows(
    tx: &Transaction<'_>,
    series: Vec<Series>,
    term: Option<&SearchTerm>,
) -> Read<Vec<HistoryRow>> {
    let ids: Vec<i64> = series.iter().map(|series| series.id).collect();
    let mut analyses = screens::analyses(tx, &ids)?;
    let mut saved_parts = screens::latest_saved_parts(tx, &ids)?;
    series
        .into_iter()
        .map(|series| {
            let matched = match term {
                Some(term) => matched(tx, &series, term)?,
                None => None,
            };
            Ok(HistoryRow {
                analyses: analyses.remove(&series.id).unwrap_or_default(),
                matched,
                saved_part: saved_parts.remove(&series.id),
                summary: series.into(),
            })
        })
        .collect()
}

fn image_names(tx: &Transaction<'_>, series: i64) -> Read<Vec<String>> {
    read::column(tx, sql!("history/member_labels"), [series])
}

fn matched(tx: &Transaction<'_>, series: &Series, term: &SearchTerm) -> Read<Option<HistoryMatch>> {
    if matches(term, &series.label) {
        return Ok(None);
    }
    let image = image_names(tx, series.id)?
        .into_iter()
        .find(|name| matches(term, name))
        .map(|name| HistoryMatch {
            kind: MatchKind::Image,
            name,
        });
    if image.is_some() {
        return Ok(image);
    }
    let files: Vec<String> = read::column(tx, sql!("history/saved_files"), [series.id])?;
    Ok(files
        .into_iter()
        .filter_map(|path| WinPath::parse(&path).ok()?.file_name().map(str::to_owned))
        .find(|name| matches(term, name))
        .map(|name| HistoryMatch {
            kind: MatchKind::Report,
            name,
        }))
}

pub(crate) fn head(
    tx: &Transaction<'_>,
    plan: &Plan<'_>,
    term: Option<&SearchTerm>,
) -> Read<Vec<HistoryRow>> {
    let mut accepted = Vec::new();
    for series in series::list(tx, sql!("history/history_head"), [plan.account])? {
        let found = match term {
            Some(term) => {
                matches(term, &series.label)
                    || image_names(tx, series.id)?
                        .iter()
                        .any(|name| matches(term, name))
            }
            None => true,
        };
        let analyses = screens::analyses_of(tx, series.id)?;
        if head_accepts(plan, &series, &analyses, found) {
            accepted.push(series);
        }
    }
    rows(tx, accepted, None)
}

pub(crate) fn report_id_matches(
    tx: &Transaction<'_>,
    scope: AccountScope,
    term: Option<&SearchTerm>,
) -> Read<Vec<i64>> {
    let Some(prefix) = term.and_then(|term| term.report_id_prefix.clone()) else {
        return Ok(Vec::new());
    };
    read::column(
        tx,
        sql!("history/report_id_matches"),
        rusqlite::params![scope.0.0, prefix],
    )
}
