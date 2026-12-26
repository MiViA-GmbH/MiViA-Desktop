use mivia_domain::batch::{ClosureReason, OPEN_SORT_AT, closed_sort_at};
use mivia_domain::ids::{BatchId, Timestamp};
use mivia_domain::natural::sort_key;
use mivia_domain::path::WinPath;
use mivia_domain::transition::IllegalTransition;
use mivia_ports::ipc::change::Change;
use mivia_ports::store::history::{NewEvent, Trigger};
use mivia_ports::store::{
    AttentionCleared, BatchModelChoice, BatchRepo, NewBatch, Origin, TxError,
};
use rusqlite::{Transaction, params};
use serde::Deserialize;

use super::SqlTx;
use super::history::json;
use crate::codec::closure_reason;
use crate::errors::SqlResult;
use crate::read::{self, Read};

impl SqlTx<'_> {
    fn check_folder(&self, origin: Origin) -> Result<Option<i64>, TxError> {
        let Origin::Folder(folder) = origin else {
            return Ok(None);
        };
        self.required(
            "SELECT id FROM watched_folder WHERE id = ?1 AND account_id = ?2",
            [folder.0, self.account()],
        )
        .map(Some)
    }

    fn is_open(&self, id: BatchId) -> Result<bool, TxError> {
        self.required(
            "SELECT open FROM batch WHERE id = ?1 AND account_id = ?2",
            [id.0, self.account()],
        )
    }

    pub(super) fn next_sort_at(&self, now: Timestamp) -> Result<i64, TxError> {
        let latest = self.required("SELECT max(sort_at) FROM batch WHERE open = 0", [])?;
        Ok(closed_sort_at(now, latest))
    }

    fn insert_choices(&self, batch_id: i64, choices: &[BatchModelChoice]) -> Result<(), TxError> {
        let mut insert = self.tx.prepare_cached(sql!("series/insert_choice")).tx()?;
        for choice in choices {
            insert
                .execute(params![
                    batch_id,
                    self.account(),
                    choice.choice.key(),
                    choice.choice.model_id,
                    choice.choice.customization_id,
                    choice.names_json,
                    choice.model_version,
                    OPEN_SORT_AT
                ])
                .tx()?;
        }
        Ok(())
    }
}

impl BatchRepo for SqlTx<'_> {
    fn open(&mut self, batch: &NewBatch) -> Result<BatchId, TxError> {
        let folder = self.check_folder(batch.origin)?;
        let origin = if folder.is_some() {
            "folder"
        } else {
            "one_off"
        };
        let id: i64 = self.required(
            sql!("series/insert_batch"),
            params![
                self.account(),
                origin,
                folder,
                batch.batch_key,
                batch.label,
                sort_key(&batch.label),
                batch.opened_at.0,
                OPEN_SORT_AT,
                batch.report_settings_json,
                batch.app_version
            ],
        )?;
        self.insert_choices(id, &batch.model_choices)?;
        let trigger = if folder.is_some() {
            Trigger::Folder
        } else {
            Trigger::SendTo
        };
        let mut event = NewEvent::new("series_opened", trigger, batch.opened_at);
        event.batch = Some(BatchId(id));
        event.after = Some(json(&[("label", batch.label.clone())]));
        self.log_event(&event)?;
        self.record(Change::History);
        Ok(BatchId(id))
    }

    fn close(
        &mut self,
        id: BatchId,
        reason: ClosureReason,
        closed_at: Timestamp,
    ) -> Result<(), TxError> {
        if !self.is_open(id)? {
            return Err(TxError::Illegal(IllegalTransition("batch")));
        }
        let sort_at = self.next_sort_at(closed_at)?;
        self.run(
            sql!("series/close_series"),
            params![id.0, closure_reason(reason), closed_at.0, sort_at],
        )?;
        self.run(
            "UPDATE batch_model_choice SET sort_at = ?2 WHERE batch_id = ?1",
            [id.0, sort_at],
        )?;
        write_search_doc(self.tx, id.0).tx()?;
        self.insert_waiting(id.0, closed_at)?;
        let mut event = NewEvent::new("series_closed", closure_trigger(reason), closed_at);
        event.batch = Some(id);
        event.after = Some(json(&[("reason", closure_reason(reason).to_owned())]));
        self.log_event(&event)?;
        self.record(Change::History);
        Ok(())
    }

    fn clear_attention(
        &mut self,
        id: BatchId,
        how: AttentionCleared,
        at: Timestamp,
    ) -> Result<(), TxError> {
        let how = match how {
            AttentionCleared::Opened => "opened",
            AttentionCleared::Dismissed => "dismissed",
        };
        let updated = self.changed_rows(
            sql!("series/clear_attention"),
            params![id.0, self.account(), at.0, how],
        )?;
        if updated > 0 {
            let mut event = NewEvent::new("attention_cleared", Trigger::User, at);
            event.batch = Some(id);
            event.after = Some(json(&[("how", how.to_owned())]));
            self.log_event(&event)?;
            self.record(Change::NeedsAttention);
            self.record(Change::History);
        }
        Ok(())
    }

    fn open_batches(&mut self) -> Result<Vec<BatchId>, TxError> {
        let ids = self.column(sql!("series/batch_open"), [self.account()])?;
        Ok(ids.into_iter().map(BatchId).collect())
    }
}

const fn closure_trigger(reason: ClosureReason) -> Trigger {
    match reason {
        ClosureReason::Manual | ClosureReason::AccountSwitch => Trigger::User,
        ClosureReason::OneOff => Trigger::SendTo,
        ClosureReason::QuietPeriod | ClosureReason::Cap | ClosureReason::Restart => {
            Trigger::Automatic
        }
    }
}

#[derive(Deserialize)]
struct SearchHead {
    label: String,
    sort_at: i64,
}

fn file_name(path: &str) -> Option<String> {
    Some(WinPath::parse(path).ok()?.file_name()?.to_owned())
}

pub(super) fn write_search_doc(tx: &Transaction<'_>, series: i64) -> Read<()> {
    let head = "SELECT label, sort_at FROM batch WHERE id = ?1 AND open = 0 AND deleted_at IS NULL";
    let Some(head) = read::record::<SearchHead>(tx, head, [series])? else {
        return Ok(());
    };
    let images: Vec<String> = read::column(tx, sql!("history/member_labels"), [series])?;
    let reports: Vec<String> = read::column(tx, sql!("history/saved_files"), [series])?;
    let text = std::iter::once(head.label)
        .chain(images)
        .chain(reports.iter().filter_map(|path| file_name(path)))
        .collect::<Vec<_>>()
        .join("\n");
    tx.execute("DELETE FROM batch_search WHERE rowid = ?1", [head.sort_at])?;
    tx.execute(
        "INSERT INTO batch_search (rowid, text) VALUES (?1, ?2)",
        params![head.sort_at, text],
    )?;
    Ok(())
}

pub(crate) fn rebuild_search(tx: &Transaction<'_>) -> Read<()> {
    tx.execute(
        "INSERT INTO batch_search (batch_search) VALUES ('delete-all')",
        [],
    )?;
    let closed = "SELECT id FROM batch WHERE open = 0 AND deleted_at IS NULL ORDER BY sort_at";
    let series: Vec<i64> = read::column(tx, closed, [])?;
    series
        .into_iter()
        .try_for_each(|id| write_search_doc(tx, id))
}
