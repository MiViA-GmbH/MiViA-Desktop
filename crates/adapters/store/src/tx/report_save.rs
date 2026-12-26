use mivia_domain::ids::{ComputationId, Fingerprint, ReportId, ReportPartId, Timestamp};
use mivia_domain::naming::Language;
use mivia_domain::output::{Format, ProbeResult, ReportFolder};
use mivia_domain::path::WinPath;
use mivia_domain::report::{PartEvent, PartState, SAVE_RETRY_MS, SaveError};
use mivia_ports::fs::Staged;
use mivia_ports::store::TxError;
use mivia_ports::store::reports::{Readable, SaveRow, SavedFile};
use rusqlite::params;
use serde::Deserialize;

use super::SqlTx;
use super::batches::write_search_doc;
use super::report_parts::readable;
use crate::codec::{known_code, report_folder};
use crate::errors::SqlResult;
use crate::sql::reports as sql;

#[derive(Deserialize)]
struct SaveRecord {
    part_id: ReportPartId,
    format: Format,
    part_no: u32,
    part_count: u32,
    staging_path: WinPath,
    size: u64,
    sha256: Fingerprint,
    intended_path: Option<WinPath>,
    language: Language,
    own_folder: Option<WinPath>,
    update_no: Option<u32>,
    label: String,
    closed_at: Timestamp,
    analysis_names: String,
    variant_names: Option<String>,
    one_off_folder: Option<WinPath>,
    watched_folder: Option<WinPath>,
    folder_mode: Option<String>,
    subfolder_name: Option<String>,
    custom_folder: Option<String>,
    #[serde(deserialize_with = "known_code")]
    probe_result: Option<ProbeResult>,
    first_member: Option<WinPath>,
}

fn one_off_home(target: WinPath) -> (WinPath, ReportFolder) {
    match (target.parent(), target.file_name()) {
        (Some(parent), Some(name)) => (parent, ReportFolder::Subfolder(name.to_owned())),
        _ => (target, ReportFolder::BesideSeries),
    }
}

impl SaveRecord {
    fn home(&mut self) -> Result<Option<(WinPath, ReportFolder)>, TxError> {
        if let Some(own) = self.own_folder.take() {
            return Ok(Some((own.clone(), ReportFolder::Custom(own))));
        }
        let (Some(root), Some(mode)) = (self.watched_folder.take(), &self.folder_mode) else {
            return Ok(self.one_off_folder.take().map(one_off_home));
        };
        let name = self.subfolder_name.take();
        let folder = report_folder(mode, name, self.custom_folder.as_deref())?;
        Ok(Some((root, folder)))
    }

    fn into_row(mut self) -> Result<SaveRow, TxError> {
        let (root, report_folder) = self.home()?.unzip();
        Ok(SaveRow {
            id: self.part_id,
            format: self.format,
            part: (self.part_no, self.part_count),
            language: self.language,
            label: self.label,
            closed_at: self.closed_at,
            analysis_json: self.analysis_names,
            variant_json: self.variant_names,
            root,
            report_folder,
            probe: self.probe_result,
            first_member: self.first_member,
            staging: self.staging_path,
            size: self.size,
            sha256: self.sha256,
            intended: self.intended_path,
            update: self.update_no,
        })
    }
}

impl SqlTx<'_> {
    pub(super) fn record_download(
        &self,
        id: ReportPartId,
        staging: &WinPath,
        staged: &Staged,
    ) -> Result<(), TxError> {
        self.run(
            "UPDATE report_part SET staging_path = ?2, size = ?3, sha256 = ?4, \
             next_attempt_at = 0 WHERE id = ?1",
            params![
                id.0,
                staging.to_string(),
                i64::try_from(staged.size).unwrap_or(i64::MAX),
                staged.sha256.0.as_slice()
            ],
        )
    }

    pub(super) fn saves_due(&self, now: Timestamp) -> Result<Vec<Readable<SaveRow>>, TxError> {
        let ids: Vec<i64> = self.column(sql::SAVE_DUE, params![self.account(), now.0])?;
        ids.into_iter()
            .map(ReportPartId)
            .map(|id| readable(id, self.read_save_row(id)))
            .collect()
    }

    pub(super) fn read_save_row(&self, id: ReportPartId) -> Result<SaveRow, TxError> {
        self.records::<SaveRecord>(sql::SAVE_ROW, [id.0, self.account()])?
            .pop()
            .ok_or(TxError::NotFound)?
            .into_row()
    }

    pub(super) fn first_save(&self) -> Result<Option<Timestamp>, TxError> {
        let next: Vec<Option<i64>> = self.column(sql::NEXT_SAVE, [self.account()])?;
        Ok(next.into_iter().flatten().next().map(Timestamp))
    }

    pub(super) fn record_saved(
        &mut self,
        id: ReportPartId,
        path: &WinPath,
        now: Timestamp,
    ) -> Result<(), TxError> {
        self.part_event(id, PartEvent::Saved, now)?;
        self.run(
            "UPDATE report_part SET file_path = ?2, saved_path = ?2, staging_path = NULL, \
             save_problem = NULL WHERE id = ?1",
            params![id.0, path.to_string()],
        )?;
        match self.log_saved(id, path, now)? {
            Some(batch) => write_search_doc(self.tx, batch).tx(),
            None => Ok(()),
        }
    }

    pub(super) fn record_save_failure(
        &mut self,
        id: ReportPartId,
        error: SaveError,
        now: Timestamp,
    ) -> Result<PartState, TxError> {
        let problem = match error {
            SaveError::Retryable(problem) => Some(problem.code()),
            SaveError::InvalidName | SaveError::TooManyClashes => None,
        };
        let after = self.part_event(id, PartEvent::SaveFailed(error), now)?;
        self.run(
            "UPDATE report_part SET save_problem = ?2, next_attempt_at = ?3 WHERE id = ?1",
            params![id.0, problem, now.plus_ms(SAVE_RETRY_MS).0],
        )?;
        Ok(after)
    }

    pub(super) fn recover_report_parts(&self, now: Timestamp) -> Result<(), TxError> {
        self.run(sql::RECOVER_POLLS, params![self.account(), now.0])?;
        self.run(sql::RECOVER_SAVES, params![self.account(), now.0])
    }

    pub(super) fn read_saved_file(&self, id: ReportPartId) -> Result<Option<SavedFile>, TxError> {
        let mut files = self.records(sql::SAVED_FILE, [id.0, self.account()])?;
        Ok(files.pop())
    }

    pub(super) fn stale_after_run_again(&mut self, id: ComputationId) -> Result<(), TxError> {
        let reports: Vec<i64> = self.column(sql::STALE_CANDIDATES, [id.0])?;
        reports
            .into_iter()
            .try_for_each(|report| self.mark_stale(ReportId(report), true))
    }
}
