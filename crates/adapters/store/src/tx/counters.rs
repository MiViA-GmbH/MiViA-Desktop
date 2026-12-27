use mivia_ports::ipc::change::Change;
use mivia_ports::store::TxError;
use serde::Deserialize;

use super::SqlTx;

#[derive(Deserialize)]
struct Attention {
    problems: i64,
    reports_problem: i64,
    reports_stale: i64,
}

impl Attention {
    const fn needed_since(&self, before: &Self) -> bool {
        self.problems > before.problems
            || self.reports_problem > before.reports_problem
            || self.reports_stale > before.reports_stale
    }
}

impl SqlTx<'_> {
    pub(super) fn batch_changed(&mut self, series: i64) {
        self.to_recount.insert(series);
        self.record(Change::BatchItems {
            batch_id: series.to_string(),
        });
    }

    pub(super) fn reports_changed(&mut self, series: Option<i64>) {
        let Some(series) = series else {
            return;
        };
        self.to_recount.insert(series);
        self.record(Change::Reports {
            batch_id: series.to_string(),
        });
    }

    pub(crate) fn recount_changed_series(&mut self) -> Result<(), TxError> {
        while let Some(series) = self.to_recount.pop_first() {
            self.recount(series)?;
        }
        Ok(())
    }

    fn recount(&mut self, series: i64) -> Result<(), TxError> {
        let before: Attention = self.first_record(sql!("series/problems"), [series])?;
        let after: Attention = self.first_record(sql!("series/recount"), [series])?;
        if after.needed_since(&before) {
            self.run(
                "UPDATE batch SET needs_attention = 1 WHERE id = ?1 AND deleted_at IS NULL",
                [series],
            )?;
        }
        if after.problems > before.problems {
            self.record(Change::NeedsAttention);
        }
        Ok(())
    }
}
