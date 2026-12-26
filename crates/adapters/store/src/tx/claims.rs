use mivia_domain::ids::{BatchId, ComputationId, Fingerprint, SourceFileId, Timestamp};
use mivia_domain::path::WinPath;
use mivia_ports::store::TxError;
use mivia_ports::store::pipeline::{AttemptRow, Fairness, SubmitRow, UploadRow};
use rusqlite::params;
use serde::Deserialize;

use super::SqlTx;
use crate::codec::root_of;

#[derive(Deserialize)]
pub(super) struct UploadRecord {
    id: SourceFileId,
    series: BatchId,
    one_off: bool,
    opened_at: Timestamp,
    arrival_seq: i64,
    path: WinPath,
    folder_path: Option<WinPath>,
    size: u64,
    fingerprint: Fingerprint,
    attempts: u32,
}

impl UploadRecord {
    pub(super) fn into_row(self) -> Result<UploadRow, TxError> {
        Ok(UploadRow {
            id: self.id,
            fairness: Fairness {
                batch: self.series,
                one_off: self.one_off,
                opened_at: self.opened_at,
                arrival_seq: self.arrival_seq,
            },
            root: root_of(self.folder_path, &self.path)?,
            path: self.path,
            size: self.size,
            fingerprint: self.fingerprint,
            attempts: self.attempts,
        })
    }
}

#[derive(Deserialize)]
pub(super) struct SubmitRecord {
    id: ComputationId,
    series: BatchId,
    one_off: bool,
    opened_at: Timestamp,
    arrival_seq: i64,
    choice_key: String,
    image_id: String,
    attempts: u32,
}

impl From<SubmitRecord> for SubmitRow {
    fn from(record: SubmitRecord) -> Self {
        Self {
            id: record.id,
            fairness: Fairness {
                batch: record.series,
                one_off: record.one_off,
                opened_at: record.opened_at,
                arrival_seq: record.arrival_seq,
            },
            choice_key: record.choice_key,
            image_id: record.image_id,
            attempts: record.attempts,
        }
    }
}

#[derive(Deserialize)]
struct AttemptHead {
    choice_key: String,
    started_at: Timestamp,
    server_offset_ms: Option<i64>,
}

#[derive(Deserialize)]
struct AttemptMember {
    id: ComputationId,
    image_id: String,
    attempts: u32,
}

impl SqlTx<'_> {
    pub(super) fn deleted_file(&self, id: SourceFileId) -> Result<Option<bool>, TxError> {
        self.value(sql!("pipeline/deleted_file"), [id.0, self.account()])
    }

    pub(super) fn deleted_computation(&self, id: ComputationId) -> Result<Option<bool>, TxError> {
        self.value(sql!("pipeline/deleted_computation"), [id.0, self.account()])
    }

    pub(super) fn attempt(&self, key: String) -> Result<AttemptRow, TxError> {
        let head: AttemptHead =
            self.first_record(sql!("pipeline/attempt"), params![key, self.account()])?;
        let members: Vec<AttemptMember> = self.records(sql!("pipeline/attempt_members"), [&key])?;
        let attempts = members.iter().map(|member| member.attempts).max();
        Ok(AttemptRow {
            key,
            choice_key: head.choice_key,
            started_at: head.started_at,
            server_offset_ms: head.server_offset_ms,
            members: members
                .into_iter()
                .map(|member| (member.id, member.image_id))
                .collect(),
            attempts: attempts.unwrap_or_default(),
        })
    }
}
