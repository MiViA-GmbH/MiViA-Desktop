use super::app::{PluginApp, on_disk};
use super::convert::{
    SITE, image_id, image_state, missing, page, part_state, refused, series, split_image, unread,
    waiting,
};
use super::files;
use super::results;
use crate::shell::cx::{Ready, parse_id};
use crate::shell::{one_off, preview, setup};
use mivia_application::errors::{not_found, pipeline_error};
use mivia_application::pipeline::{Original, PreviewSubject, SavedCheck};
use mivia_domain::ids::{BatchId, ComputationId, ModelChoice as Choice, ReportPartId};
use mivia_domain::path::WinPath;
use mivia_plugin_host::Status;
use mivia_plugin_sdk::v1::part::Part as Content;
use mivia_plugin_sdk::v1::{
    Account, CopyReportRequest, CopyReportResponse, Customization, Folder, GetAccountRequest,
    GetAccountResponse, GetAppRequest, GetAppResponse, GetResultsRequest, GetResultsResponse,
    GetSeriesRequest, GetSeriesResponse, Image, ListFoldersRequest, ListFoldersResponse,
    ListModelsRequest, ListModelsResponse, ListSeriesRequest, ListSeriesResponse, Model,
    ModelChoice, Report, Result as Computed,
};
use mivia_ports::ipc::history::HistoryFilter;
use mivia_ports::ipc::screens::Language;
use mivia_ports::ipc::views::{BatchItem, BatchSummary, ComputationItem};
use mivia_ports::queries::Queries;
use std::path::PathBuf;

impl PluginApp {
    async fn items(&self, ready: &Ready, batch: BatchId) -> Result<Vec<BatchItem>, Status> {
        let mut items = Vec::new();
        let mut after = None;
        loop {
            let page = ready.store.list_batch_items(ready.scope, batch, after);
            let page = page.await.map_err(|error| unread(&error))?;
            items.extend(page.items);
            after = page.next;
            if after.is_none() {
                return Ok(items);
            }
        }
    }

    async fn computed(
        &self,
        ready: &Ready,
        computation: &ComputationItem,
    ) -> Result<Computed, Status> {
        let found = preview::results(ready, &computation.id).await;
        let found = found.map_err(refused)?;
        if found.offline {
            return Err(Status::unavailable("the server is not reachable"));
        }
        let json = found.results_json.unwrap_or_default();
        let id = ComputationId(parse_id(&computation.id, SITE).map_err(refused)?);
        let mut parts = Vec::new();
        for mut part in results::parse(&json, &found.labels) {
            if let Some(Content::Picture(picture)) = &mut part.part {
                let Some(name) = self.picture(ready, id, &picture.staged_name).await? else {
                    continue;
                };
                picture.staged_name = name;
            }
            parts.push(part);
        }
        let choice = Choice::from_key(&computation.model_choice_key);
        Ok(Computed {
            model: choice.map(|choice| ModelChoice {
                model_id: choice.model_id,
                customization_id: choice.customization_id,
            }),
            parts,
            ..Default::default()
        })
    }

    async fn picture(
        &self,
        ready: &Ready,
        computation: ComputationId,
        filename: &str,
    ) -> Result<Option<String>, Status> {
        let staged_name = format!("result-{}-{filename}", computation.0);
        let target = files::staged(&self.staging, &staged_name)?;
        let subject = PreviewSubject::Result {
            computation,
            filename: filename.to_owned(),
        };
        let pipeline = ready.pipeline().map_err(refused)?;
        let original = pipeline.original(subject).await;
        match original.map_err(|error| refused(pipeline_error(&error, SITE)))? {
            Original::Downloaded(path) => {
                move_file(path, target).await?;
                Ok(Some(staged_name))
            }
            Original::Source(_) | Original::Unavailable(_) => Ok(None),
        }
    }
}

async fn move_file(from: WinPath, to: PathBuf) -> Result<(), Status> {
    on_disk(move || {
        let from = from.to_string();
        std::fs::copy(&from, to)?;
        std::fs::remove_file(from)
    })
    .await
}

pub(super) async fn get_app(
    plugin: &PluginApp,
    _: GetAppRequest,
) -> Result<GetAppResponse, Status> {
    let ready = plugin.cx().ready().await;
    let holds = ready.store.list_holds(ready.scope).await;
    let holds = holds.map_err(|error| unread(&error))?.holds;
    let language: Language = setup::language(&ready).await.into();
    Ok(GetAppResponse {
        version: ready.services.version.clone(),
        language: match language {
            Language::De => "de".to_owned(),
            Language::En => "en".to_owned(),
        },
        waiting: holds
            .into_iter()
            .map(|hold| waiting(hold.kind).into())
            .collect(),
    })
}

pub(super) async fn get_account(
    plugin: &PluginApp,
    _: GetAccountRequest,
) -> Result<GetAccountResponse, Status> {
    let ready = plugin.cx().ready().await;
    let account = ready.store.get_account(ready.scope).await;
    let account = account.map_err(|error| unread(&error))?;
    let remaining = one_off::remaining_uploads(&plugin.cx()).await;
    let remaining_images = remaining.map_err(refused)?;
    Ok(GetAccountResponse {
        account: account.map(|account| Account {
            name: account.display_name,
            server_url: account.server_url,
            remaining_images,
        }),
    })
}

pub(super) async fn list_folders(
    plugin: &PluginApp,
    _: ListFoldersRequest,
) -> Result<ListFoldersResponse, Status> {
    let folders = plugin.folder_views().await?.into_iter();
    Ok(ListFoldersResponse {
        folders: folders
            .map(|folder| Folder {
                id: folder.id,
                name: folder.name,
                paused: folder.paused,
                missing: folder.missing || folder.waiting_since.is_some(),
                open_series_id: folder.open_series.map(|series| series.id),
            })
            .collect(),
    })
}

pub(super) async fn list_models(
    plugin: &PluginApp,
    _: ListModelsRequest,
) -> Result<ListModelsResponse, Status> {
    let catalogue = setup::catalogue(&plugin.cx()).await.map_err(refused)?;
    if !catalogue.loaded {
        return Err(Status::unavailable("the models could not be loaded"));
    }
    let customization = |view: mivia_ports::ipc::folders::CustomizationView| Customization {
        id: view.id,
        name: view.name,
    };
    let models = catalogue.models.into_iter().map(|model| Model {
        id: model.model_id,
        name: model.name,
        customizations: model
            .customizations
            .into_iter()
            .map(customization)
            .collect(),
    });
    Ok(ListModelsResponse {
        models: models.collect(),
    })
}

pub(super) async fn list_series(
    plugin: &PluginApp,
    request: ListSeriesRequest,
) -> Result<ListSeriesResponse, Status> {
    let ready = plugin.cx().ready().await;
    let filter = HistoryFilter {
        folder: request.folder_id,
        ..HistoryFilter::default()
    };
    let after = page(&request.page_token)?;
    let found = ready.store.list_history(ready.scope, filter, after).await;
    let found = found.map_err(|error| unread(&error))?;
    let next = found.next.map(|next| format!("{}:{}", next.id, next.key));
    let rows = found.head.into_iter().chain(found.rows);
    let finished = |summary: &BatchSummary| !summary.open && summary.counts.active == 0;
    Ok(ListSeriesResponse {
        series: rows
            .map(|row| row.summary)
            .filter(|summary| !request.finished_only || finished(summary))
            .map(series)
            .collect(),
        next_page_token: next.unwrap_or_default(),
    })
}

pub(super) async fn get_series(
    plugin: &PluginApp,
    request: GetSeriesRequest,
) -> Result<GetSeriesResponse, Status> {
    let id = request.series_id;
    let batch = BatchId(parse_id(&id, SITE).map_err(refused)?);
    let ready = plugin.cx().ready().await;
    let view = ready.store.get_batch(ready.scope, batch).await;
    let view = view.map_err(|error| unread(&error))?;
    let view = view.ok_or_else(|| missing("series"))?;
    let items = plugin.items(&ready, batch).await?;
    let reports = ready.store.list_series_reports(ready.scope, batch).await;
    let reports = reports.map_err(|error| unread(&error))?.reports;
    let parts = reports.into_iter().flat_map(|report| report.parts);
    Ok(GetSeriesResponse {
        images: items
            .into_iter()
            .map(|item| Image {
                id: image_id(&id, &item.id),
                state: image_state(&item).into(),
                file_name: item.label,
            })
            .collect(),
        reports: parts
            .map(|part| Report {
                state: part_state(&part.state).into(),
                id: part.id,
                file_name: part.file_name.unwrap_or_default(),
            })
            .collect(),
        series: Some(series(view.summary)),
    })
}

pub(super) async fn get_results(
    plugin: &PluginApp,
    request: GetResultsRequest,
) -> Result<GetResultsResponse, Status> {
    let id = request.image_id;
    let (batch, item) = split_image(&id)?;
    let batch = BatchId(parse_id(batch, SITE).map_err(refused)?);
    let ready = plugin.cx().ready().await;
    let items = plugin.items(&ready, batch).await?;
    let found = items.into_iter().find(|candidate| candidate.id == item);
    let found = found.ok_or_else(|| missing("image"))?;
    let mut results = Vec::new();
    for computation in &found.computations {
        if computation.state == "done" {
            results.push(plugin.computed(&ready, computation).await?);
        }
    }
    Ok(GetResultsResponse { results })
}

pub(super) async fn copy_report(
    plugin: &PluginApp,
    request: CopyReportRequest,
) -> Result<CopyReportResponse, Status> {
    let id = parse_id(&request.report_id, SITE).map_err(refused)?;
    let ready = plugin.cx().ready().await;
    let pipeline = ready.pipeline().map_err(refused)?;
    let check = pipeline.check_saved_report(ReportPartId(id)).await;
    let path = match check.map_err(|error| refused(pipeline_error(&error, SITE)))? {
        SavedCheck::Intact(path) => path.to_string(),
        SavedCheck::Changed(_) => return Err(refused(not_found("reportChanged", SITE))),
        SavedCheck::Missing(_) => return Err(refused(not_found("reportMissing", SITE))),
    };
    let extension = path
        .rsplit_once('.')
        .map_or("pdf", |(_, extension)| extension);
    let staged_name = format!("report-{id}.{}", extension.to_ascii_lowercase());
    let target = files::staged(&plugin.staging, &staged_name)?;
    on_disk(move || std::fs::copy(path, target)).await?;
    Ok(CopyReportResponse { staged_name })
}
