use mivia_domain::batch::{ClosureReason, closed_sort_at};
use mivia_domain::ids::{BatchId, SourceFileId, Timestamp};
use mivia_domain::natural::sort_key;
use mivia_domain::source_file::SourceFileEvent;
use mivia_ports::ipc::change::Change;
use mivia_ports::store::history::{
    DeleteRequest, DeleteTarget, Deletion, MovablePart, NewEvent, Trigger,
};
use mivia_ports::store::{BatchRepo, SourceFileRepo, TxError};
use rusqlite::{OptionalExtension, params};

use super::batches::write_search_doc;
use super::history::json;
use super::{SqlTx, id_list};
use crate::errors::SqlResult;

fn deleted_event(
    request: DeleteRequest,
    deletion: &Deletion,
    label: String,
    now: Timestamp,
) -> NewEvent {
    let what = match request.target {
        DeleteTarget::Series(_) => "series",
        DeleteTarget::Image(..) => "image",
    };
    let mut event = NewEvent::new("deleted", Trigger::User, now);
    event.batch = Some(request.target.batch());
    event.after = Some(json(&[
        ("what", what.to_owned()),
        ("label", label),
        ("images", deletion.images.to_string()),
        ("reportFiles", deletion.parts.len().to_string()),
        ("server", request.server.to_string()),
    ]));
    event
}

impl SqlTx<'_> {
    fn live_batch(&self, batch: BatchId) -> Result<(bool, String), TxError> {
        let found = self
            .tx
            .query_row(
                sql!("delete/live_batch"),
                [batch.0, self.account()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .tx()?;
        found.ok_or(TxError::NotFound)
    }

    fn image_label(&self, batch: BatchId, file: SourceFileId) -> Result<String, TxError> {
        let found = self
            .tx
            .query_row(
                sql!("delete/image_label"),
                [file.0, batch.0, self.account()],
                |row| row.get(0),
            )
            .optional()
            .tx()?;
        found.ok_or(TxError::NotFound)
    }

    fn stop_work(&mut self, files: &[i64], now: Timestamp) -> Result<(), TxError> {
        for file in files {
            let id = SourceFileId(*file);
            match SourceFileRepo::apply(self, id, SourceFileEvent::Removed, now) {
                Ok(_) | Err(TxError::Illegal(_)) => {}
                Err(other) => return Err(other),
            }
            self.cancel_work(id, now)?;
        }
        Ok(())
    }

    fn saved_parts(&self, reports: &str) -> Result<Vec<MovablePart>, TxError> {
        self.records(sql!("delete/saved_parts"), [reports])
    }

    fn hide_reports(
        &self,
        reports: &[i64],
        files: bool,
        now: Timestamp,
    ) -> Result<Vec<MovablePart>, TxError> {
        let list = id_list(reports, |id| id);
        let parts = if files {
            self.saved_parts(&list)?
        } else {
            Vec::new()
        };
        self.run(sql!("delete/hide_reports"), params![list, now.0])?;
        self.run(sql!("delete/stop_parts"), [&list])?;
        Ok(parts)
    }

    fn trash_image(
        &self,
        (batch, file): (BatchId, SourceFileId),
        server: bool,
        now: Timestamp,
    ) -> Result<(), TxError> {
        let latest: Option<i64> = self
            .tx
            .query_row("SELECT max(sort_at) FROM batch WHERE open = 0", [], |row| {
                row.get(0)
            })
            .tx()?;
        let sort_at = closed_sort_at(now, latest);
        let trash: i64 = self
            .tx
            .query_row(
                sql!("delete/trash"),
                params![batch.0, now.0, sort_at, sort_key(""), server],
                |row| row.get(0),
            )
            .tx()?;
        self.run(sql!("delete/move_member"), [file.0, trash])?;
        self.run(
            "UPDATE computation SET batch_id = ?2 WHERE source_file_id = ?1",
            [file.0, trash],
        )?;
        self.run(sql!("delete/recount"), [batch.0])?;
        self.run(sql!("delete/recount"), [trash])?;
        write_search_doc(self.tx, batch.0).tx()
    }

    fn trash_series(&self, batch: BatchId) -> Result<(), TxError> {
        let sort_at: i64 = self
            .tx
            .query_row(
                "SELECT sort_at FROM batch WHERE id = ?1",
                [batch.0],
                |row| row.get(0),
            )
            .tx()?;
        self.run("DELETE FROM batch_search WHERE rowid = ?1", [sort_at])
    }

    fn affected_reports(&self, request: DeleteRequest, files: &str) -> Result<Vec<i64>, TxError> {
        let mut reports: Vec<i64> = if request.report_files {
            self.column(sql!("delete/member_reports"), [files])?
        } else {
            Vec::new()
        };
        if let DeleteTarget::Series(batch) = request.target {
            reports.extend(self.column::<i64>(sql!("delete/batch_reports"), [batch.0])?);
        }
        reports.sort_unstable();
        reports.dedup();
        Ok(reports)
    }

    fn remove_target(&self, request: DeleteRequest, now: Timestamp) -> Result<(), TxError> {
        let server = request.server;
        match request.target {
            DeleteTarget::Series(batch) => {
                self.trash_series(batch)?;
                self.run(
                    "UPDATE batch SET deleted_at = ?2, needs_attention = 0, delete_on_server = ?3 WHERE id = ?1",
                    params![batch.0, now.0, server],
                )
            }
            DeleteTarget::Image(batch, file) => self.trash_image((batch, file), server, now),
        }
    }

    fn members(
        &mut self,
        target: DeleteTarget,
        now: Timestamp,
    ) -> Result<(Vec<i64>, String), TxError> {
        let batch = target.batch();
        let (open, label) = self.live_batch(batch)?;
        match target {
            DeleteTarget::Series(_) => {
                if open {
                    BatchRepo::close(self, batch, ClosureReason::Manual, now)?;
                }
                Ok((self.column(sql!("delete/files"), [batch.0])?, label))
            }
            DeleteTarget::Image(_, file) => Ok((vec![file.0], self.image_label(batch, file)?)),
        }
    }

    pub(super) fn delete_history(
        &mut self,
        request: DeleteRequest,
        now: Timestamp,
    ) -> Result<Deletion, TxError> {
        let (files, label) = self.members(request.target, now)?;
        self.stop_work(&files, now)?;
        let list = id_list(&files, |id| id);
        let jobs: Vec<String> = self.column(sql!("delete/jobs"), [&list])?;
        let server_images: Vec<String> = self.column(sql!("delete/images"), [&list])?;
        self.run(sql!("delete/release_ledger"), [&list])?;
        let reports = self.affected_reports(request, &list)?;
        let parts = self.hide_reports(&reports, request.report_files, now)?;
        self.remove_target(request, now)?;
        let deletion = Deletion {
            images: u32::try_from(files.len()).unwrap_or(u32::MAX),
            jobs,
            server_images,
            parts,
        };
        self.log_event(&deleted_event(request, &deletion, label, now))?;
        self.record(Change::All);
        Ok(deletion)
    }
}
