use mivia_domain::hold::Gate;
use mivia_domain::ids::{ReportPartId, Timestamp};
use mivia_domain::naming::Language;
use mivia_domain::output::Format;
use mivia_domain::report::{OmittedReason, PartEvent, PartState, halve};
use mivia_ports::store::TxError;
use mivia_ports::store::reports::{PollRow, Readable, RequestRow, Rerequest, UnreadablePart};
use rusqlite::params;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::SqlTx;
use super::counters::Counts;
use crate::errors::{SqlResult, record_error};

pub(super) struct PartHead {
    pub(super) report: i64,
    format: String,
    number: i64,
    from: i64,
    to: i64,
    split: bool,
    rerequests: u32,
}

fn corrupt(what: &str) -> TxError {
    TxError::Corrupt(format!("report part {what}"))
}

pub(super) fn readable<T>(
    id: ReportPartId,
    read: Result<T, TxError>,
) -> Result<Readable<T>, TxError> {
    match read {
        Ok(row) => Ok(Ok(row)),
        Err(TxError::Corrupt(problem)) => Ok(Err(UnreadablePart { id, problem })),
        Err(other) => Err(other),
    }
}

fn narrow(value: i64) -> usize {
    usize::try_from(value).unwrap_or_default()
}

fn wide(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

type PartMember = (i64, Option<String>, String);

#[derive(Deserialize)]
struct RequestRecord {
    id: ReportPartId,
    format: Format,
    part_no: u32,
    part_count: u32,
    language: Language,
    include_images: bool,
    decimal_comma: bool,
    timezone: String,
    member_from: i64,
    member_to: i64,
    report_id: i64,
    attempts: u32,
}

impl SqlTx<'_> {
    pub(super) fn part_head(&self, id: ReportPartId) -> Result<PartHead, TxError> {
        self.tx
            .query_row(sql!("reports/part_head"), [id.0, self.account()], |row| {
                Ok(PartHead {
                    report: row.get(0)?,
                    format: row.get(1)?,
                    number: row.get(2)?,
                    from: row.get(3)?,
                    to: row.get(4)?,
                    split: row.get(5)?,
                    rerequests: row.get(6)?,
                })
            })
            .tx()
    }

    pub(super) fn report_in_flight(&self) -> Result<bool, TxError> {
        let found: Vec<i64> = self.column(sql!("reports/in_flight"), [])?;
        Ok(!found.is_empty())
    }

    pub(super) fn part_members(
        &self,
        report: i64,
        range: (i64, i64),
    ) -> Result<Vec<PartMember>, TxError> {
        self.rows(
            sql!("reports/part_members"),
            params![report, range.0, range.1],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
    }

    fn readable_parts<T: DeserializeOwned>(
        &self,
        query: &str,
        values: impl rusqlite::Params,
    ) -> Result<Vec<Readable<T>>, TxError> {
        let mut statement = self.tx.prepare_cached(query).tx()?;
        let mut rows = statement.query(values).tx()?;
        let mut parts = Vec::new();
        while let Some(row) = rows.next().tx()? {
            let id = ReportPartId(row.get("id").tx()?);
            let part = serde_rusqlite::from_row(row).map_err(|error| record_error(&error));
            parts.push(readable(id, part)?);
        }
        Ok(parts)
    }

    pub(super) fn first_request(
        &self,
        now: Timestamp,
    ) -> Result<Option<Readable<RequestRow>>, TxError> {
        if self.is_blocked(Gate::ReportRequest)? {
            return Ok(None);
        }
        let due = params![self.account(), now.0];
        let found = self.readable_parts::<RequestRecord>(sql!("reports/next_request"), due)?;
        match found.into_iter().next() {
            None => Ok(None),
            Some(Err(part)) => Ok(Some(Err(part))),
            Some(Ok(record)) => readable(record.id, self.request_row(record)).map(Some),
        }
    }

    fn request_row(&self, record: RequestRecord) -> Result<RequestRow, TxError> {
        let report = record.report_id;
        let members = self
            .part_members(report, (record.member_from, record.member_to))?
            .into_iter()
            .map(|(_, job, label)| (job.unwrap_or_default(), label))
            .collect();
        let omitted = if record.part_no == 1 {
            self.omitted(report)?
        } else {
            Vec::new()
        };
        let replaces = self
            .column(
                sql!("reports/replaces"),
                params![report, record.format.into_str()],
            )?
            .pop();
        Ok(RequestRow {
            id: record.id,
            format: record.format,
            part: (record.part_no, record.part_count),
            language: record.language,
            include_images: record.include_images,
            decimal_comma: record.decimal_comma,
            timezone: record.timezone,
            members,
            omitted,
            attempts: record.attempts,
            replaces,
        })
    }

    fn omitted(&self, report: i64) -> Result<Vec<(String, OmittedReason)>, TxError> {
        let rows: Vec<(String, String)> = self.rows(sql!("reports/omitted"), [report], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
        rows.into_iter()
            .map(|(label, code)| {
                code.parse()
                    .map(|reason| (label, reason))
                    .map_err(|_| corrupt(&code))
            })
            .collect()
    }

    pub(super) fn polls_due(&self, now: Timestamp) -> Result<Vec<Readable<PollRow>>, TxError> {
        if self.is_blocked(Gate::ReportDownload)? {
            return Ok(Vec::new());
        }
        self.readable_parts(sql!("reports/poll_due"), params![self.account(), now.0])
    }

    pub(super) fn first_poll(&self) -> Result<Option<Timestamp>, TxError> {
        let next: Vec<Option<i64>> = self.column(sql!("reports/next_poll"), [self.account()])?;
        Ok(next.into_iter().flatten().next().map(Timestamp))
    }

    pub(super) fn part_update(
        &self,
        id: ReportPartId,
        set: &str,
        value: impl rusqlite::ToSql,
    ) -> Result<(), TxError> {
        self.run(
            &format!("UPDATE report_part SET {set} WHERE id = ?1"),
            params![id.0, value],
        )
    }

    pub(super) fn ask_again(
        &mut self,
        id: ReportPartId,
        why: Rerequest,
        now: Timestamp,
    ) -> Result<PartState, TxError> {
        let head = self.part_head(id)?;
        let event = match why {
            Rerequest::Expired => PartEvent::Expired,
            Rerequest::Cancelled => PartEvent::Cancelled {
                rerequests: head.rerequests,
            },
            Rerequest::TryAgain => PartEvent::TryAgain,
        };
        let after = self.part_event(id, event, now)?;
        let rerequests = match why {
            Rerequest::Expired => i64::from(head.rerequests),
            Rerequest::Cancelled => i64::from(head.rerequests) + 1,
            Rerequest::TryAgain => 0,
        };
        self.run(sql!("reports/ask_again"), params![id.0, rerequests])?;
        Ok(after)
    }

    pub(super) fn split_part(
        &mut self,
        id: ReportPartId,
        now: Timestamp,
    ) -> Result<PartState, TxError> {
        let head = self.part_head(id)?;
        let halves = halve(&(narrow(head.from)..narrow(head.to))).filter(|_| !head.split);
        let Some((first, second)) = halves else {
            let event = PartEvent::TooLarge {
                already_split: true,
            };
            return self.part_event(id, event, now);
        };
        self.renumber_after(&head)?;
        self.run(
            sql!("reports/keep_first_half"),
            params![id.0, wide(first.end)],
        )?;
        self.run(
            sql!("reports/insert_second_half"),
            params![id.0, wide(second.start), wide(second.end)],
        )?;
        let batch: Option<i64> = self
            .column("SELECT batch_id FROM report WHERE id = ?1", [head.report])?
            .into_iter()
            .next()
            .flatten();
        let added = Counts {
            reports_total: 1,
            ..Counts::default()
        };
        self.reports_changed(batch, (Counts::default(), added), now)?;
        let event = PartEvent::TooLarge {
            already_split: false,
        };
        self.part_event(id, event, now)
    }

    fn renumber_after(&self, head: &PartHead) -> Result<(), TxError> {
        self.run(
            sql!("reports/free_next_numbers"),
            params![head.report, head.format, head.number],
        )?;
        self.run(
            sql!("reports/take_next_numbers"),
            params![head.report, head.format],
        )?;
        self.run(
            sql!("reports/count_one_more_part"),
            params![head.report, head.format],
        )
    }

    pub(super) fn lose_members(
        &self,
        id: ReportPartId,
        job_ids: &[String],
    ) -> Result<u32, TxError> {
        let head = self.part_head(id)?;
        let members = self.part_members(head.report, (head.from, head.to))?;
        let mut left = 0;
        for (seq, job, _) in members {
            if job.is_some_and(|job| job_ids.contains(&job)) {
                self.run(
                    "UPDATE report_member SET omitted = 'LOST' WHERE report_id = ?1 AND seq = ?2",
                    params![head.report, seq],
                )?;
            } else {
                left += 1;
            }
        }
        Ok(left)
    }
}
