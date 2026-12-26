use mivia_domain::computation::{ComputationEvent, ComputationState};
use mivia_domain::ids::{ComputationId, Timestamp};
use mivia_ports::store::{ComputationRepo, NewComputation, TxError};
use rusqlite::params;

use super::SqlTx;
use super::counters;
use crate::codec::{COMPUTATION_STATES, computation_state, decode};
use crate::errors::SqlResult;

impl ComputationRepo for SqlTx<'_> {
    fn add(&mut self, computation: &NewComputation) -> Result<ComputationId, TxError> {
        let id: i64 = self
            .tx
            .prepare_cached(sql!("pipeline/insert_computation"))
            .and_then(|mut statement| {
                statement.query_row(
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
                    |row| row.get(0),
                )
            })
            .tx()?;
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
        let change = (
            counters::computation(None),
            counters::computation(Some(state)),
        );
        self.batch_changed(computation.batch_id.0, change, computation.next_attempt_at)?;
        Ok(ComputationId(id))
    }

    fn apply(
        &mut self,
        id: ComputationId,
        event: ComputationEvent,
        now: Timestamp,
    ) -> Result<ComputationState, TxError> {
        let (batch_id, state, reason): (i64, String, Option<String>) = self
            .tx
            .query_row(
                "SELECT batch_id, state, reason FROM computation WHERE id = ?1 AND account_id = ?2",
                [id.0, self.account()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .tx()?;
        let stored = (state.as_str(), reason.as_deref());
        let before = decode(
            "computation",
            &COMPUTATION_STATES,
            computation_state,
            stored,
        )?;
        let after = before.apply(event)?;
        let (code, detail) = computation_state(after);
        self.tx
            .prepare_cached(sql!("pipeline/update_state"))
            .and_then(|mut statement| statement.execute(params![id.0, code, detail, now.0]))
            .tx()?;
        let change = (
            counters::computation(Some(before)),
            counters::computation(Some(after)),
        );
        self.batch_changed(batch_id, change, now)?;
        if after == ComputationState::Superseded {
            self.stale_after_run_again(id)?;
        }
        Ok(after)
    }
}
