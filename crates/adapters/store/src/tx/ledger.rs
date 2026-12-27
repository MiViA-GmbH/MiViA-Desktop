use mivia_domain::ids::{FolderId, Timestamp};
use mivia_domain::path::WinPath;
use mivia_ports::fs::WalkEntry;
use mivia_ports::store::TxError;
use mivia_ports::store::intake::KnownPath;
use rusqlite::params;

use super::SqlTx;
use crate::codec::parse_path;
use crate::errors::SqlResult;

const BASELINE: [u8; 32] = [0; 32];

impl SqlTx<'_> {
    pub(super) fn known_paths_of(&self, folder: FolderId) -> Result<Vec<KnownPath>, TxError> {
        self.records(sql!("intake/known_paths"), [folder.0, self.account()])
    }

    pub(super) fn insert_baseline(
        &self,
        folder: FolderId,
        files: &[WalkEntry],
        now: Timestamp,
    ) -> Result<(), TxError> {
        let mut upsert = self
            .tx
            .prepare_cached(sql!("intake/upsert_ledger_path"))
            .tx()?;
        for file in files {
            upsert
                .execute(params![
                    folder.0,
                    file.path.to_string(),
                    BASELINE.as_slice(),
                    i64::try_from(file.size).unwrap_or(i64::MAX),
                    file.mtime.0,
                    now.0
                ])
                .tx()?;
        }
        Ok(())
    }

    pub(super) fn drain_baseline(
        &self,
        folder: FolderId,
        since: Timestamp,
    ) -> Result<Vec<WinPath>, TxError> {
        let values = params![folder.0, BASELINE.as_slice(), since.0];
        let texts: Vec<String> = self.column(sql!("intake/baseline_paths"), values)?;
        self.run(sql!("intake/drop_baseline_paths"), values)?;
        texts.iter().map(|text| parse_path(text)).collect()
    }
}
