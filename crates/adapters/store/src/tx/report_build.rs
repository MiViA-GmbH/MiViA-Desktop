use std::cmp::Ordering;

use mivia_domain::ids::{ReportId, Timestamp};
use mivia_domain::natural;
use mivia_domain::output::Format;
use mivia_domain::report::{Membership, membership};
use mivia_ports::store::TxError;
use mivia_ports::store::reports::{ReportSpec, WaitingReport};
use rusqlite::params;
use serde::Deserialize;

use super::SqlTx;
use super::counters::{Counts, Shift};
use super::reports::Member;
use crate::codec::{COMPUTATION_STATES, computation_state, decode};

struct Candidate {
    computation: i64,
    membership: Membership,
    label: String,
    arrival: i64,
}

#[derive(Deserialize)]
struct CandidateRecord {
    computation: i64,
    state: String,
    reason: Option<String>,
    label: String,
    arrival: i64,
    rejected: bool,
}

impl CandidateRecord {
    fn into_candidate(self) -> Result<Candidate, TxError> {
        let stored = (self.state.as_str(), self.reason.as_deref());
        let state = decode(
            "computation",
            &COMPUTATION_STATES,
            computation_state,
            stored,
        )?;
        Ok(Candidate {
            computation: self.computation,
            membership: membership(state, self.rejected),
            label: self.label,
            arrival: self.arrival,
        })
    }
}

#[derive(Deserialize)]
struct ReportToBuild {
    series: i64,
    choice_key: String,
}

fn order(a: &Candidate, b: &Candidate) -> Ordering {
    natural::compare(&a.label, &b.label).then(a.arrival.cmp(&b.arrival))
}

fn members(candidates: &[Candidate]) -> Vec<Member<'_>> {
    let included = candidates
        .iter()
        .filter(|c| c.membership == Membership::Included)
        .map(|c| (c, None));
    let omitted = candidates.iter().filter_map(|c| match c.membership {
        Membership::Omitted(reason) => Some((c, Some(reason.into_str()))),
        Membership::Included | Membership::Excluded => None,
    });
    included
        .chain(omitted)
        .map(|(c, omitted)| Member {
            computation: c.computation,
            label: &c.label,
            omitted,
        })
        .collect()
}

impl SqlTx<'_> {
    pub(super) fn waiting_reports(&self) -> Result<Vec<WaitingReport>, TxError> {
        self.records(sql!("reports/waiting"), [self.account()])
    }

    pub(super) fn insert_waiting(&self, batch: i64, now: Timestamp) -> Result<(), TxError> {
        self.run(sql!("reports/insert_waiting"), params![batch, now.0])
    }

    fn candidates(&self, batch: i64, choice: &str) -> Result<Vec<Candidate>, TxError> {
        let mut candidates = self
            .records(
                sql!("reports/build_members"),
                params![batch, choice, self.account()],
            )?
            .into_iter()
            .map(CandidateRecord::into_candidate)
            .collect::<Result<Vec<_>, _>>()?;
        candidates.sort_by(order);
        Ok(candidates)
    }

    fn settle_report(&self, id: ReportId, spec: &ReportSpec, parts: i64) -> Result<(), TxError> {
        let formats: Vec<&str> = spec.formats.iter().map(Format::into_str).collect();
        let state = if parts == 0 { "nothing" } else { "creating" };
        let separator = if spec.decimal_comma { "," } else { "." };
        self.run(
            sql!("reports/settle_report"),
            params![
                id.0,
                formats.join(","),
                spec.language.into_str(),
                separator,
                spec.include_images,
                spec.timezone,
                state
            ],
        )
    }

    pub(super) fn build_report(
        &mut self,
        id: ReportId,
        spec: &ReportSpec,
        now: Timestamp,
    ) -> Result<u32, TxError> {
        let report: ReportToBuild =
            self.first_record(sql!("reports/waiting_report"), [id.0, self.account()])?;
        let candidates = self.candidates(report.series, &report.choice_key)?;
        let members = members(&candidates);
        let count = members.iter().filter(|m| m.omitted.is_none()).count();
        self.insert_members(id.0, &members)?;
        let formats: Vec<&str> = spec.formats.iter().map(Format::into_str).collect();
        let parts = if count == 0 {
            0
        } else {
            self.insert_parts(id.0, count, &formats)?
        };
        self.settle_report(id, spec, parts)?;
        let added = Counts {
            reports_total: parts,
            ..Counts::default()
        };
        self.reports_changed(Some(report.series), Shift::added(added), now)?;
        Ok(u32::try_from(parts).unwrap_or(u32::MAX))
    }
}
