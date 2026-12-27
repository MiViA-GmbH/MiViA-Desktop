use mivia_domain::ids::{SourceFileId, Timestamp};
use mivia_domain::source_file::{SourceFileEvent, SourceFileState};
use mivia_ports::store::{NewSourceFile, SourceFileRepo, TxError};
use rusqlite::params;

use super::SqlTx;
use crate::codec::{SOURCE_STATES, StoredState, decode, source_state};

impl SourceFileRepo for SqlTx<'_> {
    fn add(&mut self, file: &NewSourceFile) -> Result<SourceFileId, TxError> {
        let size = i64::try_from(file.size).map_err(|_| TxError::Conflict)?;
        let id: i64 = self.required(
            sql!("intake/insert_file"),
            params![
                self.account(),
                file.batch_id.0,
                file.path.to_string(),
                file.label,
                size,
                file.mtime.0,
                file.next_attempt_at.0
            ],
        )?;
        self.batch_changed(file.batch_id.0);
        Ok(SourceFileId(id))
    }

    fn apply(
        &mut self,
        id: SourceFileId,
        event: SourceFileEvent,
        now: Timestamp,
    ) -> Result<SourceFileState, TxError> {
        let stored: StoredState =
            self.first_record(sql!("intake/stored_state"), [id.0, self.account()])?;
        let state = (stored.state.as_str(), stored.reason.as_deref());
        let before = decode("source file", &SOURCE_STATES, source_state, state)?;
        let after = before.apply(event)?;
        let (code, detail) = source_state(after);
        self.run(
            sql!("intake/update_state"),
            params![id.0, code, detail, now.0],
        )?;
        self.batch_changed(stored.series);
        Ok(after)
    }
}
