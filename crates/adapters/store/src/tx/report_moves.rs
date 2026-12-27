use mivia_domain::ids::{BatchId, ReportId, ReportPartId, Timestamp};
use mivia_domain::naming::Language;
use mivia_domain::path::WinPath;
use mivia_ports::ipc::change::Change;
use mivia_ports::store::TxError;
use mivia_ports::store::history::{MoveSet, Moved, NewEvent, Trigger};
use rusqlite::params;
use serde::Deserialize;

use super::SqlTx;
use super::counters::{Counts, Shift};
use super::history::json;

#[derive(Deserialize)]
struct MoveHead {
    batch: Option<BatchId>,
    language: Language,
    replacement_saved: bool,
    moved: bool,
    unsaved: u32,
}

#[derive(Deserialize)]
struct PartToMove {
    series: Option<BatchId>,
    report: ReportId,
    path: Option<String>,
}

impl SqlTx<'_> {
    pub(super) fn settle(
        &mut self,
        batch: Option<i64>,
        now: Timestamp,
        keep_stale: bool,
    ) -> Result<(), TxError> {
        let Some(batch) = batch else {
            return Ok(());
        };
        let how = if keep_stale { "dismissed" } else { "opened" };
        let changed = self.changed_rows(
            sql!("reports/settle"),
            params![batch, now.0, how, keep_stale],
        )?;
        if changed > 0 {
            self.record(Change::NeedsAttention);
        }
        Ok(())
    }

    pub(super) fn keep_report(
        &mut self,
        id: ReportId,
        now: Timestamp,
    ) -> Result<Option<BatchId>, TxError> {
        let batch: Option<i64> = self.required(
            sql!("reports/keep_report"),
            params![id.0, self.account(), now.0],
        )?;
        self.settle(batch, now, true)?;
        let mut event = NewEvent::new("attention_cleared", Trigger::User, now);
        event.batch = batch.map(BatchId);
        event.report = Some(id);
        event.after = Some(json(&[("how", "kept".to_owned())]));
        self.log_event(&event)?;
        self.record(Change::History);
        Ok(batch.map(BatchId))
    }

    pub(super) fn read_move_set(&self, id: ReportId) -> Result<MoveSet, TxError> {
        let head: MoveHead = self
            .records(sql!("reports/move_head"), [id.0, self.account()])?
            .pop()
            .ok_or(TxError::NotFound)?;
        Ok(MoveSet {
            batch: head.batch,
            language: head.language,
            replacement_saved: head.replacement_saved,
            moved: head.moved,
            parts: self.records(sql!("reports/move_parts"), [id.0])?,
            unsaved: head.unsaved,
        })
    }

    pub(super) fn record_move(
        &mut self,
        part: ReportPartId,
        path: &WinPath,
        how: Moved,
    ) -> Result<(), TxError> {
        let moved: PartToMove =
            self.first_record(sql!("reports/part_to_move"), [part.0, self.account()])?;
        self.run(
            sql!("reports/record_move"),
            params![part.0, path.to_string(), moved_at(how)],
        )?;
        let (action, at) = match how {
            Moved::ToReplaced(at) => ("moved_to_replaced", at),
            Moved::Restored(at) => ("restored_from_replaced", at),
        };
        let mut event = NewEvent::new(action, Trigger::User, at);
        event.batch = moved.series;
        event.report = Some(moved.report);
        event.before = Some(json(&[("path", moved.path.unwrap_or_default())]));
        event.after = Some(json(&[("path", path.to_string())]));
        self.log_event(&event)?;
        let series = moved.series.map(|series| series.0);
        self.reports_changed(series, Shift::added(Counts::default()), at)
    }
}

const fn moved_at(how: Moved) -> Option<i64> {
    match how {
        Moved::ToReplaced(at) => Some(at.0),
        Moved::Restored(_) => None,
    }
}
