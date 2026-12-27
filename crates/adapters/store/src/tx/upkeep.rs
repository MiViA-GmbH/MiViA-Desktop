use mivia_domain::ids::{SourceFileId, Timestamp};
use mivia_domain::source_file::SourceFileEvent;
use mivia_ports::ipc::change::Change;
use mivia_ports::store::pipeline::{CatalogueRow, Clamp};
use mivia_ports::store::{SourceFileRepo, TxError};
use rusqlite::params;

use super::SqlTx;

impl SqlTx<'_> {
    pub(super) fn restart_rows(&mut self, now: Timestamp) -> Result<(), TxError> {
        let uploading: Vec<i64> =
            self.column(sql!("pipeline/uploading_files"), [self.account()])?;
        for id in uploading {
            let event = SourceFileEvent::UploadInterrupted;
            SourceFileRepo::apply(self, SourceFileId(id), event, now)?;
        }
        self.run(
            sql!("pipeline/recover_submits"),
            params![self.account(), now.0],
        )?;
        self.run(sql!("pipeline/clamp_polls"), params![self.account(), now.0])
    }

    pub(super) fn clamp_rows(&self, clamp: Clamp) -> Result<(), TxError> {
        let account = self.account();
        self.run(
            sql!("pipeline/clamp_files"),
            params![account, clamp.retry_until.0],
        )?;
        self.run(
            sql!("pipeline/clamp_computations"),
            params![account, clamp.retry_until.0],
        )?;
        self.run(
            sql!("pipeline/clamp_polls"),
            params![account, clamp.poll_until.0],
        )?;
        self.run(
            sql!("pipeline/clamp_probes"),
            params![account, clamp.probe_until.0],
        )
    }

    pub(super) fn catalogue_rows(
        &mut self,
        rows: &[CatalogueRow],
        now: Timestamp,
    ) -> Result<(), TxError> {
        self.run(sql!("pipeline/catalogue_unseen"), [self.account()])?;
        for row in rows {
            let customization = row.customization_id.as_deref().unwrap_or_default();
            let values = params![
                self.account(),
                row.model_id,
                customization,
                row.names_json,
                now.0
            ];
            self.run(sql!("pipeline/catalogue_seen"), values)?;
        }
        self.record(Change::Catalogue);
        Ok(())
    }
}
