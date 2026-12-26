use mivia_ports::store::TxError;
use mivia_ports::store::pipeline::{Leftover, LeftoverKind};
use rusqlite::params;

use super::SqlTx;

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
        self.rows(sql!("pipeline/leftovers"), [self.account()], |row| {
            let kind = if row.get(1)? {
                LeftoverKind::Image
            } else {
                LeftoverKind::Job
            };
            Ok(Leftover {
                id: row.get(0)?,
                kind,
                server_id: row.get(2)?,
            })
        })
    }
}
