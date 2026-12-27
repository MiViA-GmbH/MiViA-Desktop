use std::collections::BTreeMap;

use mivia_domain::ids::Timestamp;
use mivia_ports::ipc::views::{BatchCounts, BatchSummary, OriginView};
use mivia_ports::store::AccountScope;
use mivia_ports::time::iso_utc;
use rusqlite::{Params, Transaction, params};
use serde::Deserialize;
use serde_json::json;

use crate::read::{self, Read};

#[derive(Clone, Deserialize)]
pub(crate) struct Series {
    pub(crate) id: i64,
    pub(crate) label: String,
    pub(crate) folder_id: Option<i64>,
    open: bool,
    pub(crate) opened_at: Timestamp,
    closed_at: Option<Timestamp>,
    files: u32,
    done: u32,
    failed: u32,
    pub(crate) problems: u32,
    active_count: u32,
    reports_saved: u32,
    pub(crate) reports_problem: u32,
    reports_total: u32,
    pub(crate) reports_stale: u32,
    needs_attention: bool,
    closure_reason: Option<String>,
}

impl From<Series> for BatchSummary {
    fn from(series: Series) -> Self {
        Self {
            id: series.id.to_string(),
            label: series.label,
            origin: series
                .folder_id
                .map_or(OriginView::OneOff, |folder| OriginView::Folder {
                    folder_id: folder.to_string(),
                }),
            open: series.open,
            opened_at: iso_utc(series.opened_at),
            closed_at: series.closed_at.map(iso_utc),
            counts: BatchCounts {
                files: series.files,
                done: series.done,
                failed: series.failed,
                problems: series.problems,
                active: series.active_count,
                reports_saved: series.reports_saved,
                reports_problem: series.reports_problem,
                reports_total: series.reports_total,
                reports_stale: series.reports_stale,
            },
            needs_attention: series.needs_attention,
            closure_reason: series.closure_reason,
        }
    }
}

pub(crate) fn list(tx: &Transaction<'_>, query: &str, values: impl Params) -> Read<Vec<Series>> {
    read::records(tx, query, values)
}

pub(crate) fn by_id(
    tx: &Transaction<'_>,
    scope: AccountScope,
    ids: &[i64],
) -> Read<BTreeMap<i64, Series>> {
    let values = params![scope.0.0, json!(ids).to_string()];
    let found = list(tx, sql!("history/series_by_id"), values)?;
    Ok(found
        .into_iter()
        .map(|series| (series.id, series))
        .collect())
}
