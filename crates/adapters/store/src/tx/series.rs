use mivia_domain::ids::{BatchId, FolderId, Timestamp};
use mivia_domain::intake::BatchKey;
use mivia_domain::natural::sort_key;
use mivia_domain::path::WinPath;
use mivia_domain::source_file::SourceFileState;
use mivia_ports::store::TxError;
use mivia_ports::store::intake::OpenBatchRow;
use rusqlite::params;
use serde::Deserialize;

use super::SqlTx;
use super::counters::{self, Shift};
use super::intake::Seed;
use crate::codec::parse_path;

#[derive(Deserialize)]
struct CarriedSeries {
    folder_id: FolderId,
    batch_key: String,
    label: String,
    app_version: String,
}

impl SqlTx<'_> {
    pub(super) fn open_batch_rows(&self) -> Result<Vec<OpenBatchRow>, TxError> {
        self.records(sql!("intake/open_batch_rows"), [self.account()])
    }

    pub(super) fn paths_in(&self, batch: BatchId) -> Result<Vec<WinPath>, TxError> {
        let texts: Vec<String> = self.column(
            sql!("intake/member_paths"),
            params![batch.0, self.account()],
        )?;
        texts.iter().map(|text| parse_path(text)).collect()
    }

    pub(super) fn set_label(&self, batch: BatchId, label: &str) -> Result<(), TxError> {
        self.run(
            sql!("intake/set_series_label"),
            params![batch.0, self.account(), label, sort_key(label)],
        )
    }

    pub(super) fn set_key(
        &self,
        batch: BatchId,
        key: &BatchKey,
        label: &str,
    ) -> Result<(), TxError> {
        self.run(
            "UPDATE batch SET batch_key = ?3 WHERE id = ?1 AND account_id = ?2 AND open = 1",
            params![batch.0, self.account(), key.key],
        )?;
        self.set_label(batch, label)
    }

    pub(super) fn carry_detected(&mut self, from: BatchId, now: Timestamp) -> Result<(), TxError> {
        let detected: Vec<i64> = self.column(sql!("intake/detected_in_batch"), [from.0])?;
        if detected.is_empty() {
            return Ok(());
        }
        let series: CarriedSeries =
            self.first_record(sql!("intake/series_to_carry"), [from.0, self.account()])?;
        let to = self.open_series(&Seed {
            folder: series.folder_id,
            key: &series.batch_key,
            label: &series.label,
            opened_at: now,
            app_version: &series.app_version,
        })?;
        let removed = Shift {
            before: counters::source_file(Some(SourceFileState::Detected)),
            after: counters::source_file(None),
        };
        for id in detected {
            self.run(sql!("delete/move_member"), [id, to.0])?;
            self.batch_changed(from.0, removed, now)?;
            self.batch_changed(to.0, removed.reversed(), now)?;
        }
        self.touch_batch(to.0, now)
    }
}
