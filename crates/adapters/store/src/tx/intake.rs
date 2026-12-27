use mivia_domain::computation::ComputationEvent;
use mivia_domain::ids::{BatchId, ComputationId, FolderId, ModelChoice, SourceFileId, Timestamp};
use mivia_domain::path::WinPath;
use mivia_domain::source_file::{SourceFileEvent, SourceFileState};
use mivia_ports::store::intake::{Detected, Detection, Member};
use mivia_ports::store::{
    BatchModelChoice, BatchRepo, ComputationRepo, NewBatch, NewSourceFile, Origin, SourceFileRepo,
    TxError,
};
use rusqlite::params;
use serde::Deserialize;

use super::SqlTx;
use crate::codec::{SOURCE_STATES, decode, source_state};

pub(super) struct Seed<'a> {
    pub(super) folder: FolderId,
    pub(super) key: &'a str,
    pub(super) label: &'a str,
    pub(super) opened_at: Timestamp,
    pub(super) app_version: &'a str,
}

#[derive(Deserialize)]
struct MemberRecord {
    id: SourceFileId,
    series: BatchId,
    path: WinPath,
    state: String,
    reason: Option<String>,
    size: u64,
    mtime: Timestamp,
}

impl MemberRecord {
    fn into_member(self) -> Result<Member, TxError> {
        let stored = (self.state.as_str(), self.reason.as_deref());
        Ok(Member {
            id: self.id,
            batch_id: self.series,
            path: self.path,
            state: decode("source file", &SOURCE_STATES, source_state, stored)?,
            size: self.size,
            mtime: self.mtime,
        })
    }
}

impl SqlTx<'_> {
    pub(super) fn live_members_of(&self, folder: FolderId) -> Result<Vec<Member>, TxError> {
        self.records(sql!("intake/live_members"), [self.account(), folder.0])?
            .into_iter()
            .map(MemberRecord::into_member)
            .collect()
    }

    pub(super) fn touch_batch(&self, batch: i64, at: Timestamp) -> Result<(), TxError> {
        self.run(sql!("intake/touch_series"), params![batch, at.0])
    }

    pub(super) fn batch_of(&self, id: SourceFileId) -> Result<i64, TxError> {
        self.value(
            "SELECT batch_id FROM source_file WHERE id = ?1 AND account_id = ?2",
            [id.0, self.account()],
        )?
        .ok_or(TxError::NotFound)
    }

    fn folder_choices(&self, folder: FolderId) -> Result<Vec<BatchModelChoice>, TxError> {
        let choices: Vec<ModelChoice> = self.records(sql!("intake/folder_choices"), [folder.0])?;
        Ok(choices
            .into_iter()
            .map(|choice| BatchModelChoice {
                choice,
                names_json: "{}".to_owned(),
                model_version: None,
            })
            .collect())
    }

    pub(super) fn open_series(&mut self, seed: &Seed<'_>) -> Result<BatchId, TxError> {
        let found: Option<i64> = self.value(
            sql!("intake/open_batch_by_key"),
            params![self.account(), seed.key],
        )?;
        if let Some(id) = found {
            return Ok(BatchId(id));
        }
        let report_settings: Option<String> = self.value(
            "SELECT report_settings FROM watched_folder WHERE id = ?1",
            [seed.folder.0],
        )?;
        let batch = NewBatch {
            origin: Origin::Folder(seed.folder),
            batch_key: seed.key.to_owned(),
            label: seed.label.to_owned(),
            opened_at: seed.opened_at,
            report_settings_json: report_settings.ok_or(TxError::NotFound)?,
            app_version: seed.app_version.to_owned(),
            model_choices: self.folder_choices(seed.folder)?,
        };
        BatchRepo::open(self, &batch)
    }

    pub(super) fn cancel_work(&mut self, id: SourceFileId, now: Timestamp) -> Result<(), TxError> {
        let ids: Vec<i64> = self.column(sql!("intake/open_computations_of_file"), [id.0])?;
        for computation in ids {
            ComputationRepo::apply(
                self,
                ComputationId(computation),
                ComputationEvent::Cancel,
                now,
            )?;
        }
        self.run(sql!("intake/release_ledger_of_file"), [id.0])
    }

    pub(super) fn detect_file(&mut self, detection: &Detection) -> Result<Detected, TxError> {
        let batch_id = self.open_series(&Seed {
            folder: detection.folder,
            key: &detection.key.key,
            label: &detection.series_label,
            opened_at: detection.activity,
            app_version: &detection.app_version,
        })?;
        let id = SourceFileRepo::add(
            self,
            &NewSourceFile {
                batch_id,
                path: detection.path.clone(),
                label: detection.label.clone(),
                size: 0,
                mtime: detection.activity,
                next_attempt_at: detection.next_attempt_at,
            },
        )?;
        self.touch_batch(batch_id.0, detection.activity)?;
        let files: Option<u32> = self.value(
            "SELECT count(*) FROM source_file WHERE batch_id = ?1",
            [batch_id.0],
        )?;
        Ok(Detected {
            id,
            batch: batch_id,
            files: files.ok_or(TxError::NotFound)?,
        })
    }

    pub(super) fn remove_file(&mut self, id: SourceFileId, now: Timestamp) -> Result<(), TxError> {
        SourceFileRepo::apply(self, id, SourceFileEvent::Removed, now)?;
        self.cancel_work(id, now)?;
        let batch = self.batch_of(id)?;
        self.touch_batch(batch, now)
    }

    pub(super) fn change_file(&mut self, id: SourceFileId, now: Timestamp) -> Result<(), TxError> {
        let state = SourceFileRepo::apply(self, id, SourceFileEvent::ContentChanged, now)?;
        if state != SourceFileState::Detected {
            return Err(TxError::Conflict);
        }
        let batch = self.batch_of(id)?;
        self.touch_batch(batch, now)
    }
}
