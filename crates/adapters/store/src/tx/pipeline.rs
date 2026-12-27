use mivia_domain::computation::ComputationEvent;
use mivia_domain::hold::Gate;
use mivia_domain::ids::{BatchId, ComputationId, SourceFileId, Timestamp};
use mivia_domain::path::WinPath;
use mivia_domain::source_file::SourceFileEvent;
use mivia_ports::store::pipeline::{
    AttemptRow, CatalogueRow, Clamp, JobRecord, Leftover, LeftoverKind, NewAttempt, PipelineRepo,
    PollRow, Retry, SubmitRow, UploadRow,
};
use mivia_ports::store::{ComputationRepo, SourceFileRepo, TxError};
use rusqlite::params;
use serde_json::json;

use super::claims::{SubmitRecord, UploadRecord};
use super::{SqlTx, id_list};
use crate::codec::parse_path;
use crate::sql::CLAIM_LIMIT;

impl PipelineRepo for SqlTx<'_> {
    fn upload_due(
        &mut self,
        now: Timestamp,
        exclude: &[SourceFileId],
        skip_batches: &[BatchId],
    ) -> Result<Vec<UploadRow>, TxError> {
        if self.is_blocked(Gate::Upload)? {
            return Ok(Vec::new());
        }
        let values = params![
            self.account(),
            now.0,
            id_list(exclude, |id| id.0),
            CLAIM_LIMIT,
            id_list(skip_batches, |id| id.0)
        ];
        self.records(sql!("pipeline/upload_due"), values)?
            .into_iter()
            .map(UploadRecord::into_row)
            .collect()
    }

    fn upload_canary(&mut self, now: Timestamp) -> Result<Vec<UploadRow>, TxError> {
        let values = params![self.account(), now.0, "[]", CLAIM_LIMIT, "[]"];
        self.records(sql!("pipeline/upload_due"), values)?
            .into_iter()
            .map(UploadRecord::into_row)
            .collect()
    }

    fn uploaded(
        &mut self,
        id: SourceFileId,
        image_id: &str,
        now: Timestamp,
    ) -> Result<(), TxError> {
        if let Some(server) = self.deleted_file(id)? {
            return self.leftover(server, LeftoverKind::Image, image_id);
        }
        SourceFileRepo::apply(self, id, SourceFileEvent::UploadSucceeded, now)?;
        self.run(sql!("pipeline/store_uploaded"), params![id.0, image_id])
    }

    fn upload_retry(
        &mut self,
        id: SourceFileId,
        retry: Retry,
        now: Timestamp,
    ) -> Result<(), TxError> {
        if self.deleted_file(id)?.is_some() {
            return Ok(());
        }
        SourceFileRepo::apply(self, id, SourceFileEvent::UploadInterrupted, now)?;
        self.run(
            "UPDATE source_file SET next_attempt_at = ?2, attempts = ?3 WHERE id = ?1",
            params![id.0, retry.at.0, retry.attempts],
        )
    }

    fn file_failed(
        &mut self,
        id: SourceFileId,
        event: SourceFileEvent,
        now: Timestamp,
    ) -> Result<(), TxError> {
        if self.deleted_file(id)?.is_some() {
            return Ok(());
        }
        let state = SourceFileRepo::apply(self, id, event, now)?;
        if state.is_terminal() {
            self.cancel_work(id, now)?;
        }
        Ok(())
    }

    fn image_gone(&mut self, image_id: &str, now: Timestamp) -> Result<(), TxError> {
        let ids: Vec<i64> = self.column(
            sql!("pipeline/files_with_image"),
            params![self.account(), image_id],
        )?;
        for id in ids {
            SourceFileRepo::apply(self, SourceFileId(id), SourceFileEvent::ImageGone, now)?;
        }
        Ok(())
    }

    fn submit_due(
        &mut self,
        now: Timestamp,
        exclude: &[ComputationId],
        skip_batches: &[BatchId],
    ) -> Result<Vec<SubmitRow>, TxError> {
        if self.is_blocked(Gate::Submit)? {
            return Ok(Vec::new());
        }
        let values = params![
            self.account(),
            now.0,
            id_list(exclude, |id| id.0),
            CLAIM_LIMIT,
            id_list(skip_batches, |id| id.0)
        ];
        let due: Vec<SubmitRecord> = self.records(sql!("pipeline/submit_due"), values)?;
        Ok(due.into_iter().map(SubmitRow::from).collect())
    }

    fn submit_canary(&mut self, now: Timestamp) -> Result<Vec<SubmitRow>, TxError> {
        let values = params![self.account(), now.0, "[]", 1, "[]"];
        let due: Vec<SubmitRecord> = self.records(sql!("pipeline/submit_due"), values)?;
        Ok(due.into_iter().map(SubmitRow::from).collect())
    }

    fn next_poll(&mut self) -> Result<Option<Timestamp>, TxError> {
        let next = self.value(sql!("pipeline/next_poll"), [self.account()])?;
        Ok(next.flatten().map(Timestamp))
    }

    fn next_upload(&mut self, now: Timestamp) -> Result<Option<Timestamp>, TxError> {
        self.next_time(sql!("pipeline/next_upload"), now)
    }

    fn next_submit(&mut self, now: Timestamp) -> Result<Option<Timestamp>, TxError> {
        self.next_time(sql!("pipeline/next_submit"), now)
    }

    fn next_recovery(&mut self, now: Timestamp) -> Result<Option<Timestamp>, TxError> {
        self.next_time(sql!("pipeline/next_recovery"), now)
    }

    fn begin_attempt(&mut self, attempt: &NewAttempt, now: Timestamp) -> Result<(), TxError> {
        let images: Vec<&str> = attempt
            .members
            .iter()
            .map(|(_, image)| image.as_str())
            .collect();
        let image_ids = json!(images).to_string();
        self.run(
            sql!("pipeline/insert_attempt"),
            params![
                attempt.key,
                self.account(),
                attempt.choice_key,
                image_ids,
                attempt.started_at.0,
                attempt.server_offset_ms
            ],
        )?;
        for (id, _) in &attempt.members {
            let queued = ComputationRepo::apply(self, *id, ComputationEvent::SubmitClaimed, now);
            match queued {
                Ok(_) | Err(TxError::Illegal(_)) => {}
                Err(other) => return Err(other),
            }
            self.run(
                sql!("pipeline/store_attempt_key"),
                params![id.0, attempt.key],
            )?;
        }
        Ok(())
    }

    fn record_job(
        &mut self,
        id: ComputationId,
        job: &JobRecord,
        now: Timestamp,
    ) -> Result<(), TxError> {
        if let Some(server) = self.deleted_computation(id)? {
            return self.leftover(server, LeftoverKind::Job, &job.job_id);
        }
        ComputationRepo::apply(self, id, ComputationEvent::Job(job.outcome), now)?;
        self.run(
            sql!("pipeline/record_job"),
            params![
                id.0,
                job.job_id,
                job.result_id,
                job.submitted_at.0,
                job.next_poll_at.0
            ],
        )
    }

    fn computation_event(
        &mut self,
        id: ComputationId,
        event: ComputationEvent,
        now: Timestamp,
    ) -> Result<(), TxError> {
        if self.deleted_computation(id)?.is_some() {
            return Ok(());
        }
        ComputationRepo::apply(self, id, event, now)?;
        if event == ComputationEvent::Ambiguous {
            self.run(
                "UPDATE computation SET recovery_due = ?2 WHERE id = ?1",
                params![id.0, now.0],
            )?;
        }
        if matches!(event, ComputationEvent::JobGone { resubmitted: false }) {
            self.run(
                "UPDATE computation SET resubmitted = 1, server_job_id = NULL WHERE id = ?1",
                [id.0],
            )?;
        }
        Ok(())
    }

    fn computation_retry(&mut self, id: ComputationId, retry: Retry) -> Result<(), TxError> {
        self.run(
            "UPDATE computation SET next_attempt_at = ?2, attempts = ?3 WHERE id = ?1",
            params![id.0, retry.at.0, retry.attempts],
        )
    }

    fn recovery_due(
        &mut self,
        now: Timestamp,
        exclude: &[String],
    ) -> Result<Vec<AttemptRow>, TxError> {
        let excluded = json!(exclude).to_string();
        let mut keys: Vec<String> = self.column(
            sql!("pipeline/recovery_keys"),
            params![self.account(), now.0, excluded, CLAIM_LIMIT],
        )?;
        keys.sort();
        keys.dedup();
        keys.into_iter().map(|key| self.attempt(key)).collect()
    }

    fn job_known(&mut self, job_id: &str) -> Result<bool, TxError> {
        let found: Vec<i64> = self.column(sql!("pipeline/job_known"), [job_id])?;
        Ok(!found.is_empty())
    }

    fn preview_source(&mut self, id: SourceFileId) -> Result<Option<WinPath>, TxError> {
        let found: Vec<String> = self.column(
            sql!("pipeline/preview_source"),
            params![id.0, self.account()],
        )?;
        found.first().map(|path| parse_path(path)).transpose()
    }

    fn preview_job(&mut self, id: ComputationId) -> Result<Option<String>, TxError> {
        let found: Vec<String> =
            self.column(sql!("pipeline/preview_job"), params![id.0, self.account()])?;
        Ok(found.into_iter().next())
    }

    fn preview_model(&mut self, id: ComputationId) -> Result<Option<String>, TxError> {
        let found: Vec<String> = self.column(
            sql!("pipeline/preview_model"),
            params![id.0, self.account()],
        )?;
        Ok(found.into_iter().next())
    }

    fn poll_due(
        &mut self,
        now: Timestamp,
        exclude: &[ComputationId],
        limit: u32,
    ) -> Result<Vec<PollRow>, TxError> {
        if self.is_blocked(Gate::StatusPoll)? {
            return Ok(Vec::new());
        }
        let values = params![self.account(), now.0, id_list(exclude, |id| id.0), limit];
        self.records(sql!("pipeline/poll_due"), values)
    }

    fn set_next_poll(&mut self, id: ComputationId, at: Timestamp) -> Result<(), TxError> {
        self.run(
            "UPDATE computation SET next_poll_at = ?3 WHERE id = ?1 AND account_id = ?2",
            params![id.0, self.account(), at.0],
        )
    }

    fn computing_count(&mut self) -> Result<u64, TxError> {
        let counts: Vec<i64> = self.column(sql!("pipeline/computing_count"), [self.account()])?;
        Ok(counts
            .first()
            .map_or(0, |n| u64::try_from(*n).unwrap_or_default()))
    }

    fn recover_after_restart(&mut self, now: Timestamp) -> Result<(), TxError> {
        self.restart_rows(now)
    }

    fn clamp_schedule(&mut self, clamp: Clamp) -> Result<(), TxError> {
        self.clamp_rows(clamp)
    }

    fn replace_catalogue(&mut self, rows: &[CatalogueRow], now: Timestamp) -> Result<(), TxError> {
        self.catalogue_rows(rows, now)
    }

    fn leftovers(&mut self) -> Result<Vec<Leftover>, TxError> {
        self.server_leftovers()
    }

    fn cleaned(&mut self, id: i64) -> Result<(), TxError> {
        self.run("DELETE FROM server_cleanup WHERE id = ?1", [id])
    }

    fn queued_choices(&mut self) -> Result<Vec<(ComputationId, String)>, TxError> {
        self.records(sql!("pipeline/queued_choices"), [self.account()])
    }
}
