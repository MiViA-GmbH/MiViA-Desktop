use std::collections::BTreeMap;

use mivia_domain::ids::ReportPartId;
use mivia_domain::naming::{Language, NameParts, ReportName, report_name};
use mivia_domain::output::{Format, ProbeResult, ReportHome, next_clash};
use mivia_domain::path::WinPath;
use mivia_domain::report::{PartEvent, SaveError, SaveProblem};
use mivia_ports::fs::{FsError, SaveTarget};
use mivia_ports::store::reports::{Rerequest, SaveRow};

use super::{Pipeline, PipelineError, Tick};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SavedCheck {
    Intact(WinPath),
    Changed(WinPath),
    Missing(Option<WinPath>),
}

struct Plan {
    destination: Destination,
    name: ReportName,
}

const fn save_error(error: FsError) -> SaveError {
    match error {
        FsError::AccessDenied => SaveError::Retryable(SaveProblem::Denied),
        FsError::DiskFull => SaveError::Retryable(SaveProblem::DiskFull),
        FsError::SharingViolation => SaveError::Retryable(SaveProblem::Busy),
        FsError::Link => SaveError::Retryable(SaveProblem::Moved),
        FsError::InvalidName => SaveError::InvalidName,
        FsError::Exists => SaveError::TooManyClashes,
        FsError::NotFound
        | FsError::NetworkUnavailable
        | FsError::NotADirectory
        | FsError::CloudOnly
        | FsError::Changed
        | FsError::Io => SaveError::Retryable(SaveProblem::Unreachable),
    }
}

struct Destination {
    folder: WinPath,
    base: WinPath,
    create: bool,
    direct: bool,
}

fn destination(row: &SaveRow) -> Option<Destination> {
    let ReportHome { root, folder } = row.home.as_ref()?;
    let member = row.first_member.as_ref();
    let relative = member.and_then(|path| root.relative_components(path));
    Some(Destination {
        folder: folder.target(root, relative.unwrap_or_default()).ok()?,
        base: folder.base(root),
        create: folder.creates(),
        direct: row.probe == Some(ProbeResult::CreateOnly),
    })
}

fn localized(names_json: &str, language: Language) -> String {
    let names: BTreeMap<String, String> = serde_json::from_str(names_json).unwrap_or_default();
    names
        .get(&language.to_string())
        .or_else(|| names.get(&Language::En.to_string()))
        .cloned()
        .unwrap_or_default()
}

impl Pipeline {
    pub async fn save_tick(&self) -> Result<Tick, PipelineError> {
        let now = self.now();
        let rows = self
            .write(move |tx, scope| tx.reports(scope).save_due(now))
            .await?;
        if rows.is_empty() {
            let next = self
                .write(|tx, scope| tx.reports(scope).next_save())
                .await?;
            return Ok(next.map_or(Tick::Idle, Tick::DueAt));
        }
        for row in rows {
            let row = match row {
                Ok(row) => row,
                Err(part) => {
                    self.set_aside(part).await?;
                    continue;
                }
            };
            let Some(plan) = self.plan(&row, None) else {
                tracing::warn!(part = row.id.0, "report.noFolder");
                continue;
            };
            self.save_part(&row, &plan, true).await?;
        }
        Ok(Tick::Busy)
    }

    pub async fn save_elsewhere(
        &self,
        id: ReportPartId,
        folder: WinPath,
    ) -> Result<(), PipelineError> {
        let row = self
            .write(move |tx, scope| tx.reports(scope).save_row(id))
            .await?;
        if let Some(plan) = self.plan(&row, Some(folder)) {
            self.save_part(&row, &plan, false).await?;
        }
        Ok(())
    }

    pub async fn discard_report_part(&self, id: ReportPartId) -> Result<(), PipelineError> {
        let row = self
            .write(move |tx, scope| tx.reports(scope).save_row(id))
            .await?;
        self.part_event(id, PartEvent::Discard).await?;
        self.remove_quietly(&row.staging).await;
        Ok(())
    }

    pub async fn check_saved_report(&self, id: ReportPartId) -> Result<SavedCheck, PipelineError> {
        let saved = self
            .write(move |tx, scope| tx.reports(scope).saved_file(id))
            .await?;
        let Some(saved) = saved else {
            return Ok(SavedCheck::Missing(None));
        };
        let check = match self.ports.fs.digest(&saved.path).await {
            Ok(found) if found == (saved.size, saved.sha256) => SavedCheck::Intact(saved.path),
            Ok(_) => SavedCheck::Changed(saved.path),
            Err(_) => SavedCheck::Missing(Some(saved.path)),
        };
        if matches!(check, SavedCheck::Changed(_)) {
            tracing::warn!(part = id.0, "report.changedAfterSave");
        }
        Ok(check)
    }

    pub async fn try_again_report_part(&self, id: ReportPartId) -> Result<(), PipelineError> {
        let now = self.now();
        self.write(move |tx, scope| tx.reports(scope).rerequest(id, Rerequest::TryAgain, now))
            .await?;
        self.wakers.reports.notify_one();
        self.wakers.saver.notify_one();
        Ok(())
    }

    fn plan(&self, row: &SaveRow, elsewhere: Option<WinPath>) -> Option<Plan> {
        let destination = match elsewhere {
            Some(folder) => Destination {
                base: folder.clone(),
                folder,
                create: false,
                direct: false,
            },
            None => destination(row)?,
        };
        let analysis = localized(&row.analysis_json, row.language);
        let variant = row
            .variant_json
            .as_deref()
            .map(|json| localized(json, row.language));
        let parts = NameParts {
            stamp: self.ports.clock.local_stamp(row.closed_at),
            label: &row.label,
            analysis: &analysis,
            variant: variant.as_deref(),
            part: Some(row.part),
            update: row.update,
            data: row.format == Format::Csv,
            language: row.language,
        };
        let name = report_name(
            &parts,
            destination.folder.to_string().encode_utf16().count(),
        );
        Some(Plan { destination, name })
    }

    async fn adopted(&self, row: &SaveRow, plan: &Plan) -> Option<WinPath> {
        let intended = row.intended.as_ref()?;
        match self.ports.fs.digest(intended).await {
            Ok(found) if found == (row.size, row.sha256) => Some(intended.clone()),
            Ok(_) if plan.destination.direct => {
                self.remove_quietly(intended).await;
                None
            }
            Ok(_) | Err(_) => None,
        }
    }

    async fn save_part(
        &self,
        row: &SaveRow,
        plan: &Plan,
        adopt: bool,
    ) -> Result<(), PipelineError> {
        let found = if adopt {
            self.adopted(row, plan).await
        } else {
            None
        };
        let outcome = match found {
            Some(path) => Ok(path),
            None => self.write_part(row, plan).await?,
        };
        let (id, now) = (row.id, self.now());
        match outcome {
            Ok(path) => {
                self.write(move |tx, scope| tx.reports(scope).saved(id, &path, now))
                    .await?;
                self.remove_quietly(&row.staging).await;
                tracing::info!(part = id.0, "report.saved");
                tracing::info!(target: "perf", "report_saved");
            }
            Err(error) => {
                let state = self
                    .write(move |tx, scope| tx.reports(scope).save_failed(id, error, now))
                    .await?;
                tracing::warn!(part = id.0, ?error, ?state, "report.notSaved");
            }
        }
        Ok(())
    }

    async fn write_part(
        &self,
        row: &SaveRow,
        plan: &Plan,
    ) -> Result<Result<WinPath, SaveError>, PipelineError> {
        let fs = &self.ports.fs;
        let names = match fs.list_names(&plan.destination.folder).await {
            Ok(names) => names,
            Err(FsError::NotFound) => Vec::new(),
            Err(error) => return Ok(Err(save_error(error))),
        };
        let Ok(clash) = next_clash(&names, &plan.name) else {
            return Ok(Err(SaveError::TooManyClashes));
        };
        let Ok(intended) = plan.destination.folder.join(&plan.name.file_name(clash)) else {
            return Ok(Err(SaveError::InvalidName));
        };
        let id = row.id;
        self.write(move |tx, scope| tx.reports(scope).intend(id, &intended))
            .await?;
        let target = SaveTarget {
            folder: plan.destination.folder.clone(),
            base: plan.destination.base.clone(),
            name: plan.name.clone(),
            clash,
            temp_prefix: format!("~mivia-{id}-"),
            direct: plan.destination.direct,
            create: plan.destination.create,
        };
        Ok(fs
            .save_report(&row.staging, &target)
            .await
            .map_err(save_error))
    }
}
