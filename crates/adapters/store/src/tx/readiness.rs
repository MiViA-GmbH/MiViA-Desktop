use mivia_domain::computation::ComputationEvent;
use mivia_domain::ids::{BatchId, ComputationId, Fingerprint, FolderId, SourceFileId, Timestamp};
use mivia_domain::path::WinPath;
use mivia_domain::readiness::Attempts;
use mivia_domain::source_file::{Classification, SourceFileEvent};
use mivia_ports::fs::ImageRead;
use mivia_ports::store::intake::{Classified, ContentLookup, KnownPath, ProbeRow, Sighting};
use mivia_ports::store::{ComputationRepo, NewComputation, SourceFileRepo, TxError};
use rusqlite::params;
use serde::Deserialize;

use super::SqlTx;
use crate::codec::root_of;

#[derive(Deserialize)]
struct ReadyRow {
    series: i64,
    folder: Option<FolderId>,
    path: String,
    old_content: Option<Fingerprint>,
    copy_of: Option<SourceFileId>,
}

#[derive(Deserialize)]
struct ProbeRecord {
    id: SourceFileId,
    folder_path: Option<WinPath>,
    path: WinPath,
    attempts: u32,
    first_busy_at: Option<Timestamp>,
}

impl ProbeRecord {
    fn into_row(self) -> Result<ProbeRow, TxError> {
        Ok(ProbeRow {
            id: self.id,
            root: root_of(self.folder_path, &self.path)?,
            path: self.path,
            attempts: Attempts {
                count: self.attempts,
                first_busy_at: self.first_busy_at,
            },
        })
    }
}

#[derive(Deserialize)]
struct PlannedComputation {
    series: BatchId,
    choice_key: String,
    app_version: String,
    known_computation: Option<ComputationId>,
    known_is_done: bool,
}

fn ms(stat_value: u64) -> i64 {
    i64::try_from(stat_value).unwrap_or(i64::MAX)
}

impl SqlTx<'_> {
    pub(super) fn claim_probe_rows(
        &self,
        now: Timestamp,
        exclude: &[SourceFileId],
        limit: u32,
    ) -> Result<Vec<ProbeRow>, TxError> {
        let excluded = super::id_list(exclude, |id| id.0);
        let values = params![self.account(), now.0, excluded, limit];
        self.records(sql!("intake/claim_probes"), values)?
            .into_iter()
            .map(ProbeRecord::into_row)
            .collect()
    }

    pub(super) fn set_retry(
        &self,
        id: SourceFileId,
        at: Timestamp,
        attempts: Attempts,
    ) -> Result<(), TxError> {
        self.run(
            sql!("intake/retry_probe"),
            params![
                id.0,
                self.account(),
                at.0,
                attempts.count,
                attempts.first_busy_at.map(|first| first.0)
            ],
        )
    }

    fn lookup(
        &self,
        id: SourceFileId,
        row: &ReadyRow,
        fingerprint: Fingerprint,
    ) -> Result<ContentLookup, TxError> {
        let print = fingerprint.0.as_slice();
        let folder = row.folder.map(|folder| folder.0);
        let earlier: Option<i64> = self.value(
            sql!("intake/earlier_in_batch"),
            params![row.series, print, id.0],
        )?;
        let in_ledger: Option<i64> =
            self.value(sql!("intake/in_ledger"), params![folder, print])?;
        let paths: Vec<KnownPath> =
            self.records(sql!("intake/paths_with_content"), params![folder, print])?;
        let (same, other): (Vec<KnownPath>, Vec<KnownPath>) = paths
            .into_iter()
            .partition(|known| known.path.to_string() == row.path);
        Ok(ContentLookup {
            earlier_in_batch: earlier.map(SourceFileId),
            in_ledger: in_ledger.is_some(),
            same_path: !same.is_empty(),
            other_paths: other,
        })
    }

    pub(super) fn mark_ready(
        &mut self,
        id: SourceFileId,
        read: &ImageRead,
        now: Timestamp,
    ) -> Result<Sighting, TxError> {
        let row: ReadyRow = self.first_record(sql!("intake/ready_row"), [id.0, self.account()])?;
        SourceFileRepo::apply(self, id, SourceFileEvent::ReadinessPassed, now)?;
        let (fingerprint, stat) = (read.fingerprint, read.stat);
        self.run(
            sql!("intake/store_read"),
            params![
                id.0,
                fingerprint.0.as_slice(),
                ms(stat.size),
                stat.mtime.0,
                stat.change_time.0
            ],
        )?;
        self.touch_batch(row.series, now)?;
        if row.old_content == Some(fingerprint) {
            self.record_seen(&row, read, now)?;
            return Ok(Sighting::Unchanged {
                copy_of: row.copy_of,
            });
        }
        if row.old_content.is_some() {
            self.drop_old_content(id, now)?;
        }
        let lookup = self.lookup(id, &row, fingerprint)?;
        self.record_seen(&row, read, now)?;
        Ok(Sighting::Fresh(lookup))
    }

    fn record_seen(&self, row: &ReadyRow, read: &ImageRead, now: Timestamp) -> Result<(), TxError> {
        let Some(folder) = row.folder else {
            return Ok(());
        };
        self.run(
            sql!("intake/upsert_ledger_path"),
            params![
                folder.0,
                row.path,
                read.fingerprint.0.as_slice(),
                ms(read.stat.size),
                read.stat.mtime.0,
                now.0
            ],
        )
    }

    fn drop_old_content(&mut self, id: SourceFileId, now: Timestamp) -> Result<(), TxError> {
        self.cancel_work(id, now)?;
        let done: Vec<i64> = self.column(sql!("intake/done_computations_of_file"), [id.0])?;
        for computation in done {
            ComputationRepo::apply(
                self,
                ComputationId(computation),
                ComputationEvent::RunAgain,
                now,
            )?;
        }
        self.run(
            "UPDATE source_file SET copy_of = NULL WHERE id = ?1",
            [id.0],
        )
    }

    pub(super) fn classify_file(
        &mut self,
        id: SourceFileId,
        outcome: Classified,
        now: Timestamp,
    ) -> Result<(), TxError> {
        let class = match outcome {
            Classified::Copy(of) => {
                self.run(
                    "UPDATE source_file SET copy_of = ?2 WHERE id = ?1",
                    [id.0, of.0],
                )?;
                Classification::CopyInBatch
            }
            Classified::KnownFile => Classification::KnownFile,
            Classified::KnownContent => Classification::KnownContent,
            Classified::New => Classification::New,
        };
        SourceFileRepo::apply(self, id, SourceFileEvent::Classified(class), now)?;
        if matches!(outcome, Classified::New | Classified::KnownContent) {
            self.create_computations(id, now)?;
        }
        Ok(())
    }

    fn create_computations(&mut self, id: SourceFileId, now: Timestamp) -> Result<(), TxError> {
        let plans: Vec<PlannedComputation> =
            self.records(sql!("intake/computation_plan"), [id.0])?;
        for plan in plans {
            let reused_from = plan.known_computation.filter(|_| plan.known_is_done);
            let key = plan.choice_key;
            let computation = ComputationRepo::add(
                self,
                &NewComputation {
                    batch_id: plan.series,
                    source_file_id: id,
                    model_choice_key: key.clone(),
                    model_version: None,
                    app_version: plan.app_version,
                    next_attempt_at: now,
                    reused_from,
                },
            )?;
            if plan.known_computation.is_none() {
                self.run(
                    sql!("intake/claim_ledger"),
                    params![id.0, key, computation.0],
                )?;
            }
        }
        Ok(())
    }
}
