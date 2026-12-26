use mivia_domain::ids::Timestamp;
use mivia_ports::ipc::change::Change;
use mivia_ports::store::{AccountScope, SentImages, TxError};
use rusqlite::params;
use serde::Deserialize;

use super::SqlTx;

#[derive(Deserialize)]
struct PendingRecord {
    spool_ids: String,
    paths: String,
}

fn list(json: &str) -> Result<Vec<String>, TxError> {
    serde_json::from_str(json).map_err(|_| TxError::Corrupt(format!("pending one-off {json}")))
}

fn text(items: &[String]) -> String {
    serde_json::to_string(items).unwrap_or_else(|_| "[]".to_owned())
}

impl SqlTx<'_> {
    pub(super) fn read_pending(&self, scope: AccountScope) -> Result<Option<SentImages>, TxError> {
        let query = "SELECT spool_ids, paths FROM pending_one_off WHERE account_id = ?1";
        let found: Vec<PendingRecord> = self.records(query, [scope.0.0])?;
        found
            .into_iter()
            .next()
            .map(|pending| {
                Ok(SentImages {
                    spool_ids: list(&pending.spool_ids)?,
                    paths: list(&pending.paths)?,
                })
            })
            .transpose()
    }

    pub(super) fn write_pending(
        &mut self,
        scope: AccountScope,
        pending: Option<&SentImages>,
        now: Timestamp,
    ) -> Result<(), TxError> {
        self.run(
            "DELETE FROM pending_one_off WHERE account_id = ?1",
            [scope.0.0],
        )?;
        if let Some(pending) = pending {
            self.run(
                sql!("intake/insert_pending_one_off"),
                params![
                    scope.0.0,
                    text(&pending.spool_ids),
                    text(&pending.paths),
                    now.0
                ],
            )?;
        }
        self.record(Change::OneOff);
        Ok(())
    }
}
