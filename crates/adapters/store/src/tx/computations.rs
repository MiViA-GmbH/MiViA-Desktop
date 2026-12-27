use mivia_domain::computation::{ComputationEvent, ComputationState};
use mivia_domain::ids::{ComputationId, Timestamp};
use mivia_ports::store::{ComputationRepo, NewComputation, TxError};
use rusqlite::params;

use super::SqlTx;
use super::counters::{self, Shift};
use crate::codec::{COMPUTATION_STATES, StoredState, computation_state, decode};

impl ComputationRepo for SqlTx<'_> {
    fn add(&mut self, computation: &NewComputation) -> Result<ComputationId, TxError> {
        let id: i64 = self.required(
            sql!("pipeline/insert_computation"),
            params![
                self.account(),
                computation.source_file_id.0,
                computation.model_choice_key,
                computation.model_version,
                computation.next_attempt_at.0,
                computation.app_version,
                computation.batch_id.0,
                computation.reused_from.map(|from| from.0)
            ],
        )?;
        self.run(
            sql!("pipeline/link_successor"),
            params![
                id,
                computation.source_file_id.0,
                computation.model_choice_key
            ],
        )?;
        let state = if computation.reused_from.is_some() {
            ComputationState::Done { reused: true }
        } else {
            ComputationState::Queued
        };
        let change = Shift {
            before: counters::computation(None),
            after: counters::computation(Some(state)),
        };
        self.batch_changed(computation.batch_id.0, change, computation.next_attempt_at)?;
        Ok(ComputationId(id))
    }

    fn apply(
        &mut self,
        id: ComputationId,
        event: ComputationEvent,
        now: Timestamp,
    ) -> Result<ComputationState, TxError> {
        let stored: StoredState =
            self.first_record(sql!("pipeline/stored_state"), [id.0, self.account()])?;
        let state = (stored.state.as_str(), stored.reason.as_deref());
        let before = decode("computation", &COMPUTATION_STATES, computation_state, state)?;
        let after = before.apply(event)?;
        let (code, detail) = computation_state(after);
        self.run(
            sql!("pipeline/update_state"),
            params![id.0, code, detail, now.0],
        )?;
        let change = Shift {
            before: counters::computation(Some(before)),
            after: counters::computation(Some(after)),
        };
        self.batch_changed(stored.series, change, now)?;
        if after == ComputationState::Superseded {
            self.stale_after_run_again(id)?;
        }
        Ok(after)
    }
}
