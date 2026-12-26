use mivia_domain::ids::{ReportId, ReportPartId, Timestamp};
use mivia_domain::report::{PartEvent, PartState, split_parts};
use mivia_ports::ipc::change::Change;
use mivia_ports::store::{NewReport, TxError};
use rusqlite::params;
use serde::Deserialize;

use super::SqlTx;
use super::counters::{self, Counts, Shift};
use crate::codec::{PART_STATES, decode, part_state};
use crate::errors::SqlResult;

#[derive(Deserialize)]
struct PartRecord {
    series: Option<i64>,
    state: String,
    reason: Option<String>,
    in_stale_report: bool,
}

#[derive(Deserialize)]
struct StaleRecord {
    series: Option<i64>,
    stale: bool,
    counts: bool,
    parts: i64,
}

pub(super) struct Member<'a> {
    pub(super) computation: i64,
    pub(super) label: &'a str,
    pub(super) omitted: Option<&'a str>,
}

fn index(value: usize) -> Result<i64, TxError> {
    i64::try_from(value).map_err(|_| TxError::Conflict)
}

impl SqlTx<'_> {
    pub(super) fn insert_members(
        &self,
        report_id: i64,
        members: &[Member<'_>],
    ) -> Result<(), TxError> {
        let mut insert = self.tx.prepare_cached(sql!("reports/insert_member")).tx()?;
        for (seq, member) in (1_i64..).zip(members) {
            let values = params![
                report_id,
                seq,
                member.computation,
                member.label,
                self.account(),
                member.omitted
            ];
            if insert.execute(values).tx()? == 0 {
                return Err(TxError::NotFound);
            }
        }
        Ok(())
    }

    pub(super) fn insert_parts(
        &self,
        report_id: i64,
        included: usize,
        formats: &[&str],
    ) -> Result<i64, TxError> {
        let parts = split_parts(included);
        let count = index(parts.len())?;
        let mut insert = self.tx.prepare_cached(sql!("reports/insert_part")).tx()?;
        for format in formats {
            for (number, range) in (1_i64..).zip(&parts) {
                let values = params![
                    report_id,
                    number,
                    count,
                    format,
                    index(range.start)?,
                    index(range.end)?
                ];
                insert.execute(values).tx()?;
            }
        }
        Ok(count * index(formats.len())?)
    }

    pub(super) fn reports_changed(
        &mut self,
        batch: Option<i64>,
        change: Shift,
        now: Timestamp,
    ) -> Result<(), TxError> {
        let Some(batch_id) = batch else {
            return Ok(());
        };
        counters::shift(self.tx, batch_id, change, now).tx()?;
        self.record(Change::Reports {
            batch_id: batch_id.to_string(),
        });
        Ok(())
    }

    pub(super) fn create_report(&mut self, report: &NewReport) -> Result<ReportId, TxError> {
        let id: i64 = self.required(
            sql!("reports/insert_report"),
            params![
                self.account(),
                report.batch_id.0,
                report.model_choice_key,
                report.formats.join(","),
                report.language,
                report.created_at.0,
                report.app_version
            ],
        )?;
        let members: Vec<Member<'_>> = report
            .members
            .iter()
            .map(|(computation, label)| Member {
                computation: computation.0,
                label,
                omitted: None,
            })
            .collect();
        self.insert_members(id, &members)?;
        let formats: Vec<&str> = report.formats.iter().map(String::as_str).collect();
        let parts = self.insert_parts(id, members.len(), &formats)?;
        let added = Counts {
            reports_total: parts,
            ..Counts::default()
        };
        self.reports_changed(
            Some(report.batch_id.0),
            Shift::added(added),
            report.created_at,
        )?;
        Ok(ReportId(id))
    }

    pub(super) fn report_parts(&self, id: ReportId) -> Result<Vec<ReportPartId>, TxError> {
        let ids = self.column(sql!("reports/part_ids"), [id.0, self.account()])?;
        Ok(ids.into_iter().map(ReportPartId).collect())
    }

    pub(super) fn part_event(
        &mut self,
        id: ReportPartId,
        event: PartEvent,
        now: Timestamp,
    ) -> Result<PartState, TxError> {
        let part: PartRecord =
            self.first_record(sql!("reports/part_row"), [id.0, self.account()])?;
        let stored = (part.state.as_str(), part.reason.as_deref());
        let before = decode("report part", &PART_STATES, part_state, stored)?;
        let after = before.apply(event)?;
        let (code, detail) = part_state(after);
        self.run(
            sql!("reports/update_part"),
            params![id.0, code, detail, now.0],
        )?;
        let change = Shift {
            before: counters::part(Some(before), part.in_stale_report),
            after: counters::part(Some(after), part.in_stale_report),
        };
        self.reports_changed(part.series, change, now)?;
        Ok(after)
    }

    pub(super) fn mark_stale(&mut self, id: ReportId, stale: bool) -> Result<(), TxError> {
        let report: StaleRecord =
            self.first_record(sql!("reports/stale_state"), [id.0, self.account()])?;
        self.run(
            "UPDATE report SET stale = ?2 WHERE id = ?1",
            params![id.0, stale],
        )?;
        let counted = |stale: bool| Counts {
            reports_stale: i64::from(stale && report.counts) * report.parts,
            ..Counts::default()
        };
        let change = Shift {
            before: counted(report.stale),
            after: counted(stale),
        };
        self.reports_changed(report.series, change, Timestamp(0))
    }
}
