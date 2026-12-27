use mivia_domain::ids::{BatchId, ComputationId, ReportId, ReportPartId, Timestamp};
use mivia_domain::label::MEMBER_LABEL_MAX_CHARS;
use mivia_domain::natural::sort_key;
use mivia_domain::path::WinPath;
use mivia_domain::sanitise::clean_text;
use mivia_domain::transition::IllegalTransition;
use mivia_ports::ipc::change::Change;
use mivia_ports::store::TxError;
use mivia_ports::store::history::{
    DeleteRequest, Deletion, HistoryRepo, MemberCandidate, MoveSet, Moved, NewCustomReport,
    NewEvent, Trigger,
};
use rusqlite::params;
use serde::Deserialize;

use super::SqlTx;
use super::batches::write_search_doc;
use crate::codec::{COMPUTATION_STATES, computation_state, decode};
use crate::errors::SqlResult;

#[derive(Deserialize)]
struct SavedPart {
    series: Option<BatchId>,
    report: ReportId,
    details: String,
}

#[derive(Deserialize)]
struct CandidateRecord {
    computation: ComputationId,
    series: BatchId,
    choice_key: String,
    label: String,
    arrival: i64,
    state: String,
    reason: Option<String>,
    file_rejected: bool,
    done_at: Option<Timestamp>,
}

impl CandidateRecord {
    fn into_candidate(self) -> Result<MemberCandidate, TxError> {
        let stored = (self.state.as_str(), self.reason.as_deref());
        Ok(MemberCandidate {
            computation: self.computation,
            batch: self.series,
            choice_key: self.choice_key,
            label: self.label,
            arrival: self.arrival,
            state: decode(
                "computation",
                &COMPUTATION_STATES,
                computation_state,
                stored,
            )?,
            file_rejected: self.file_rejected,
            done_at: self.done_at,
        })
    }
}

pub(super) fn json(pairs: &[(&str, String)]) -> String {
    let map: serde_json::Map<String, serde_json::Value> = pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), serde_json::Value::String(value.clone())))
        .collect();
    serde_json::Value::Object(map).to_string()
}

fn series_label(label: &str) -> String {
    let cleaned = clean_text(label);
    cleaned
        .trim()
        .chars()
        .take(MEMBER_LABEL_MAX_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

impl SqlTx<'_> {
    pub(super) fn log_event(&mut self, event: &NewEvent) -> Result<(), TxError> {
        let values = params![
            event.at.0,
            self.actor.tz,
            self.actor.windows_user,
            self.account(),
            event.batch.map(|batch| batch.0),
            event.report.map(|report| report.0),
            event.action,
            event.trigger.to_string(),
            event.before,
            event.after
        ];
        self.run(sql!("history/insert_event"), values)?;
        if let Some(batch) = event.batch {
            self.record(Change::BatchItems {
                batch_id: batch.0.to_string(),
            });
        }
        Ok(())
    }

    pub(super) fn log_saved(
        &mut self,
        part: ReportPartId,
        path: &WinPath,
        now: Timestamp,
    ) -> Result<Option<i64>, TxError> {
        let saved: SavedPart = self.first_record(sql!("history/saved_part"), [part.0])?;
        let mut event = NewEvent::new("report_saved", Trigger::Automatic, now);
        event.batch = saved.series;
        event.report = Some(saved.report);
        let mut after: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(&saved.details).unwrap_or_default();
        after.insert("path".to_owned(), path.to_string().into());
        event.after = Some(serde_json::Value::Object(after).to_string());
        self.log_event(&event)?;
        Ok(saved.series.map(|series| series.0))
    }

    fn rename_series(&mut self, id: BatchId, label: &str, now: Timestamp) -> Result<(), TxError> {
        let label = series_label(label);
        let before: String = self.required(
            "SELECT label FROM batch WHERE id = ?1 AND account_id = ?2 AND deleted_at IS NULL",
            [id.0, self.account()],
        )?;
        let allowed: bool = self.required(sql!("history/renamable"), [id.0])?;
        if !allowed || label.is_empty() {
            return Err(TxError::Illegal(IllegalTransition("rename")));
        }
        self.run(
            "UPDATE batch SET label = ?2, label_user_set = 1, label_sort = ?3 WHERE id = ?1",
            params![id.0, label, sort_key(&label)],
        )?;
        write_search_doc(self.tx, id.0).tx()?;
        let mut event = NewEvent::new("series_renamed", Trigger::User, now);
        event.batch = Some(id);
        event.before = Some(json(&[("label", before)]));
        event.after = Some(json(&[("label", label)]));
        self.log_event(&event)?;
        self.record(Change::History);
        Ok(())
    }

    fn report_candidates(&self, batches: &[BatchId]) -> Result<Vec<MemberCandidate>, TxError> {
        let mut out = Vec::new();
        for batch in batches {
            let query = sql!("history/candidates");
            let found: Vec<CandidateRecord> = self.records(query, [batch.0, self.account()])?;
            for record in found {
                out.push(record.into_candidate()?);
            }
        }
        Ok(out)
    }
}

impl HistoryRepo for SqlTx<'_> {
    fn log(&mut self, event: &NewEvent) -> Result<(), TxError> {
        self.log_event(event)
    }

    fn rename(&mut self, id: BatchId, label: &str, now: Timestamp) -> Result<(), TxError> {
        self.rename_series(id, label, now)
    }

    fn candidates(&mut self, batches: &[BatchId]) -> Result<Vec<MemberCandidate>, TxError> {
        self.report_candidates(batches)
    }

    fn create_custom(&mut self, report: &NewCustomReport) -> Result<ReportId, TxError> {
        self.insert_custom(report)
    }

    fn update_stale(&mut self, id: ReportId, now: Timestamp) -> Result<ReportId, TxError> {
        self.update_report(id, now)
    }

    fn keep_as_is(&mut self, id: ReportId, now: Timestamp) -> Result<Option<BatchId>, TxError> {
        self.keep_report(id, now)
    }

    fn move_set(&mut self, id: ReportId) -> Result<MoveSet, TxError> {
        self.read_move_set(id)
    }

    fn moved(&mut self, part: ReportPartId, path: &WinPath, how: Moved) -> Result<(), TxError> {
        self.record_move(part, path, how)
    }

    fn delete(&mut self, request: DeleteRequest, now: Timestamp) -> Result<Deletion, TxError> {
        self.delete_history(request, now)
    }
}
