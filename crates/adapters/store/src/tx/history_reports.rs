use mivia_domain::ids::{BatchId, ReportId, Timestamp};
use mivia_domain::output::Format;
use mivia_domain::report::{Membership, membership};
use mivia_domain::transition::IllegalTransition;
use mivia_ports::ipc::change::Change;
use mivia_ports::store::TxError;
use mivia_ports::store::history::{NewCustomReport, NewEvent, Trigger};
use rusqlite::params;
use serde::Deserialize;

use super::SqlTx;
use super::counters::{Counts, Shift};
use super::history::json;
use super::reports::Member;
use crate::codec::{COMPUTATION_STATES, computation_state, decode};

const LOOP_GUARD: usize = 1000;

#[derive(Deserialize)]
struct Successor {
    superseded_by: Option<i64>,
    state: String,
    reason: Option<String>,
    rejected: bool,
}

#[derive(Deserialize)]
struct ReportToUpdate {
    series: Option<i64>,
    formats: String,
    stale: bool,
    replaced_by: Option<i64>,
}

#[derive(Deserialize)]
struct OldMember {
    computation: i64,
    label: String,
}

struct UpdatedMember {
    computation: i64,
    label: String,
    membership: Membership,
}

fn custom_members(report: &NewCustomReport) -> Vec<Member<'_>> {
    report
        .members
        .iter()
        .map(|member| Member {
            computation: member.computation.0,
            label: &member.label,
            omitted: member.omitted,
        })
        .collect()
}

fn created_event(report: &NewCustomReport, id: i64, formats: String) -> NewEvent {
    let mut event = NewEvent::new("custom_report_created", Trigger::User, report.created_at);
    event.report = Some(ReportId(id));
    event.after = Some(json(&[
        ("name", report.name.clone()),
        ("analysis", report.choice_key.clone()),
        ("formats", formats),
        ("language", report.spec.language.to_string()),
        ("images", report.members.len().to_string()),
    ]));
    event
}

fn updated_event(batch: Option<i64>, old: ReportId, new: i64, now: Timestamp) -> NewEvent {
    let mut event = NewEvent::new("report_updated", Trigger::User, now);
    event.batch = batch.map(BatchId);
    event.report = Some(ReportId(new));
    event.before = Some(json(&[("report", old.0.to_string())]));
    event.after = Some(json(&[("report", new.to_string())]));
    event
}

impl SqlTx<'_> {
    fn add_parts(
        &self,
        report: i64,
        members: &[Member<'_>],
        formats: &str,
    ) -> Result<i64, TxError> {
        self.insert_members(report, members)?;
        let included = members.iter().filter(|m| m.omitted.is_none()).count();
        let formats: Vec<String> = formats
            .split(',')
            .filter(|format| !format.is_empty())
            .map(str::to_owned)
            .collect();
        if included == 0 {
            self.run(
                "UPDATE report SET state = 'nothing' WHERE id = ?1",
                [report],
            )?;
            return Ok(0);
        }
        self.insert_parts(report, included, &formats)
    }

    fn insert_custom_row(&self, report: &NewCustomReport, formats: &str) -> Result<i64, TxError> {
        let separator = if report.spec.decimal_comma { "," } else { "." };
        let values = params![
            self.account(),
            report.choice_key,
            report.name,
            formats,
            report.spec.language.to_string(),
            separator,
            report.spec.include_images,
            report.spec.timezone,
            report.created_at.0,
            report.app_version,
            report.folder.to_string()
        ];
        self.required(sql!("reports/insert_custom"), values)
    }

    pub(super) fn insert_custom(&mut self, report: &NewCustomReport) -> Result<ReportId, TxError> {
        let formats: Vec<String> = report.spec.formats.iter().map(Format::to_string).collect();
        let formats = formats.join(",");
        let id = self.insert_custom_row(report, &formats)?;
        self.add_parts(id, &custom_members(report), &formats)?;
        self.log_event(&created_event(report, id, formats))?;
        self.record(Change::History);
        Ok(ReportId(id))
    }

    fn latest(&self, computation: i64) -> Result<(i64, Membership), TxError> {
        let mut current = computation;
        for _ in 0..LOOP_GUARD {
            let found: Successor = self.first_record(sql!("reports/successor"), [current])?;
            let Some(next) = found.superseded_by else {
                let stored = (found.state.as_str(), found.reason.as_deref());
                let state = decode(
                    "computation",
                    &COMPUTATION_STATES,
                    computation_state,
                    stored,
                )?;
                if !state.is_terminal() {
                    return Err(TxError::Conflict);
                }
                return Ok((current, membership(state, found.rejected)));
            };
            current = next;
        }
        Err(TxError::Corrupt("supersede loop".to_owned()))
    }

    fn report_to_update(&self, id: ReportId) -> Result<ReportToUpdate, TxError> {
        let report: ReportToUpdate =
            self.first_record(sql!("reports/report_to_update"), [id.0, self.account()])?;
        if report.stale && report.replaced_by.is_none() {
            Ok(report)
        } else {
            Err(TxError::Illegal(IllegalTransition("update")))
        }
    }

    fn successors(&self, id: ReportId) -> Result<Vec<UpdatedMember>, TxError> {
        let old: Vec<OldMember> = self.records(sql!("reports/members_to_update"), [id.0])?;
        old.into_iter()
            .map(|member| {
                let (computation, membership) = self.latest(member.computation)?;
                Ok(UpdatedMember {
                    computation,
                    label: member.label,
                    membership,
                })
            })
            .collect()
    }

    pub(super) fn update_report(
        &mut self,
        id: ReportId,
        now: Timestamp,
    ) -> Result<ReportId, TxError> {
        let ReportToUpdate {
            series, formats, ..
        } = self.report_to_update(id)?;
        let latest = self.successors(id)?;
        let new_id: i64 = self.required(sql!("reports/copy_report"), params![id.0, now.0])?;
        let parts = self.add_parts(new_id, &ordered_members(&latest), &formats)?;
        let old_parts: i64 = self.required(
            "SELECT count(*) FROM report_part WHERE report_id = ?1",
            [id.0],
        )?;
        self.run(
            "UPDATE report SET replaced_by = ?2 WHERE id = ?1",
            [id.0, new_id],
        )?;
        let before = Counts {
            reports_stale: old_parts,
            ..Counts::default()
        };
        let after = Counts {
            reports_total: parts,
            ..Counts::default()
        };
        self.reports_changed(series, Shift { before, after }, now)?;
        self.settle(series, now, false)?;
        self.log_event(&updated_event(series, id, new_id, now))?;
        self.record(Change::History);
        Ok(ReportId(new_id))
    }
}

fn ordered_members(latest: &[UpdatedMember]) -> Vec<Member<'_>> {
    let included = latest
        .iter()
        .filter(|updated| updated.membership == Membership::Included)
        .map(|updated| (updated, None));
    let omitted = latest
        .iter()
        .filter_map(|updated| match updated.membership {
            Membership::Omitted(reason) => Some((updated, Some(reason))),
            Membership::Included | Membership::Excluded => None,
        });
    included
        .chain(omitted)
        .map(|(updated, omitted)| Member {
            computation: updated.computation,
            label: &updated.label,
            omitted,
        })
        .collect()
}
