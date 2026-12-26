use mivia_ports::store::TxError;
use mivia_ports::store::telemetry::{
    DAY_MS, Dropped, NewTelemetryRow, TelemetryRepo, TelemetryRow, Unsent,
};
use rusqlite::params;
use serde::Deserialize;

use super::SqlTx;

#[derive(Deserialize)]
struct DayCounter {
    seq: i64,
    day: i64,
    events: u64,
}

#[derive(Deserialize)]
struct Sender {
    session_id: String,
    account_id: Option<String>,
}

fn overflow(unsent: Unsent, max_events: u64, max_bytes: u64) -> u64 {
    let by_events = unsent.events.saturating_sub(max_events);
    let by_bytes = unsent
        .bytes
        .saturating_sub(max_bytes)
        .saturating_mul(unsent.events)
        .div_ceil(unsent.bytes.max(1));
    by_events.max(by_bytes).max(1)
}

fn count(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn deleted(rows: usize) -> u64 {
    rows as u64
}

impl SqlTx<'_> {
    fn delete_oldest(&self, interaction: bool, limit: u64) -> Result<u64, TxError> {
        let values = params![interaction, count(limit)];
        self.changed_rows(sql!("telemetry/delete_oldest"), values)
            .map(deleted)
    }

    fn insert_event(&self, seq: i64, new: &NewTelemetryRow) -> Result<(), TxError> {
        self.run(
            sql!("telemetry/insert_event"),
            params![
                seq,
                new.session_id,
                new.account_id,
                new.recorded_at,
                new.name,
                new.category,
                new.interaction,
                new.payload
            ],
        )
    }
}

impl TelemetryRepo for SqlTx<'_> {
    fn append(&mut self, rows: &[NewTelemetryRow], day_limit: u64) -> Result<Dropped, TxError> {
        let mut counter: DayCounter = self.first_record(sql!("telemetry/counter"), [])?;
        let mut dropped = Dropped::default();
        for new in rows {
            let today = new.recorded_at.div_euclid(DAY_MS);
            if today != counter.day {
                counter.day = today;
                counter.events = 0;
            }
            if counter.events < day_limit {
                counter.seq += 1;
                counter.events += 1;
                self.insert_event(counter.seq, new)?;
            } else if new.interaction {
                dropped.interaction += 1;
            } else {
                dropped.core += 1;
            }
        }
        self.run(
            "UPDATE telemetry_counter SET seq = ?1, day = ?2, day_events = ?3 WHERE id = 1",
            params![counter.seq, counter.day, count(counter.events)],
        )?;
        Ok(dropped)
    }

    fn enforce_caps(&mut self, max_events: u64, max_bytes: u64) -> Result<Dropped, TxError> {
        let mut dropped = Dropped::default();
        loop {
            let unsent = self.unsent()?;
            if unsent.events <= max_events && unsent.bytes <= max_bytes {
                return Ok(dropped);
            }
            let chunk = overflow(unsent, max_events, max_bytes);
            let interaction = self.delete_oldest(true, chunk)?;
            dropped.interaction += interaction;
            if interaction == 0 {
                let core = self.delete_oldest(false, chunk)?;
                dropped.core += core;
                if core == 0 {
                    return Ok(dropped);
                }
            }
        }
    }

    fn save_session(&mut self, session_id: &str, resource: &str) -> Result<(), TxError> {
        self.run(
            sql!("telemetry/save_session"),
            params![session_id, resource],
        )
    }

    fn session_resource(&mut self, session_id: &str) -> Result<Option<String>, TxError> {
        self.value(
            "SELECT resource FROM telemetry_session WHERE session_id = ?1",
            [session_id],
        )
    }

    fn pending_batch(&mut self) -> Result<Vec<TelemetryRow>, TxError> {
        self.records(sql!("telemetry/pending_batch"), [])
    }

    fn candidates(&mut self, limit: u32) -> Result<Vec<TelemetryRow>, TxError> {
        let senders: Vec<Sender> = self.records(sql!("telemetry/oldest_unsent"), [])?;
        let Some(sender) = senders.into_iter().next() else {
            return Ok(Vec::new());
        };
        self.records(
            sql!("telemetry/candidates"),
            params![sender.session_id, sender.account_id, limit],
        )
    }

    fn assign_batch(&mut self, batch_id: &str, seqs: &[i64]) -> Result<(), TxError> {
        for seq in seqs {
            self.run(
                "UPDATE telemetry_event SET batch_id = ?1 WHERE seq = ?2 AND sent_at IS NULL",
                params![batch_id, seq],
            )?;
        }
        Ok(())
    }

    fn release_batch(&mut self, batch_id: &str) -> Result<(), TxError> {
        self.run(sql!("telemetry/release_batch"), [batch_id])
    }

    fn drop_rows(&mut self, seqs: &[i64]) -> Result<(), TxError> {
        for seq in seqs {
            self.run("DELETE FROM telemetry_event WHERE seq = ?1", [seq])?;
        }
        Ok(())
    }

    fn mark_sent(&mut self, batch_id: &str, at: i64) -> Result<(), TxError> {
        self.run(
            "UPDATE telemetry_event SET sent_at = ?2 WHERE batch_id = ?1 AND sent_at IS NULL",
            params![batch_id, at],
        )
    }

    fn unsent(&mut self) -> Result<Unsent, TxError> {
        self.first_record(sql!("telemetry/unsent"), [])
    }

    fn delete_unsent(&mut self) -> Result<u64, TxError> {
        self.changed_rows("DELETE FROM telemetry_event WHERE sent_at IS NULL", [])
            .map(deleted)
    }

    fn prune_sent(&mut self, before: i64) -> Result<u64, TxError> {
        self.changed_rows(
            "DELETE FROM telemetry_event WHERE sent_at IS NOT NULL AND sent_at < ?1",
            [before],
        )
        .map(deleted)
    }

    fn delete_sent(&mut self) -> Result<u64, TxError> {
        self.changed_rows("DELETE FROM telemetry_event WHERE sent_at IS NOT NULL", [])
            .map(deleted)
    }

    fn sent_since(&mut self, since: i64) -> Result<Vec<TelemetryRow>, TxError> {
        self.records(sql!("telemetry/sent_since"), [since])
    }
}
