use mivia_ports::store::TxError;
use mivia_ports::store::pipeline::{Leftover, LeftoverKind};
use rusqlite::params;
use serde::Deserialize;

use super::SqlTx;

#[derive(Deserialize)]
struct LeftoverRecord {
    id: i64,
    is_image: bool,
    server_id: String,
}

impl SqlTx<'_> {
    pub(super) fn leftover(
        &self,
        server: bool,
        kind: LeftoverKind,
        id: &str,
    ) -> Result<(), TxError> {
        if !server {
            return Ok(());
        }
        let code = match kind {
            LeftoverKind::Job => "job",
            LeftoverKind::Image => "image",
        };
        self.run(sql!("pipeline/leftover"), params![self.account(), code, id])
    }

    pub(super) fn server_leftovers(&self) -> Result<Vec<Leftover>, TxError> {
        let found: Vec<LeftoverRecord> =
            self.records(sql!("pipeline/leftovers"), [self.account()])?;
        Ok(found
            .into_iter()
            .map(|leftover| Leftover {
                id: leftover.id,
                kind: if leftover.is_image {
                    LeftoverKind::Image
                } else {
                    LeftoverKind::Job
                },
                server_id: leftover.server_id,
            })
            .collect())
    }
}
