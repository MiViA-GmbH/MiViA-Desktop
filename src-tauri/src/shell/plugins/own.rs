use std::time::{Duration, Instant};

use mivia_domain::ids::BatchId;
use mivia_domain::label::member_label;
use mivia_domain::path::WinPath;
use mivia_plugin_host::Status;
use mivia_plugin_sdk::v1::{
    AddSourceImageRequest, AddSourceImageResponse, FinishSourceSeriesRequest,
    FinishSourceSeriesResponse, GetSecretRequest, GetSecretResponse, GetSettingsResponse,
    SaveSettingsRequest, SaveSettingsResponse, SetStatusRequest, SetStatusResponse,
};
use mivia_ports::ipc::history::HistoryFilter;
use mivia_ports::ipc::views::{BatchSummary, FolderView};
use mivia_ports::queries::Queries;
use mivia_ports::time::iso_utc;

use super::app::{PluginApp, on_disk};
use super::convert::{SITE, missing, refused, unread};
use super::fields::add_defaults;
use super::source_state::{Added, Closed, Key, StatusEntry};
use super::{UseError, files, kept, window};
use crate::shell::cx::{now, parse_id};
use crate::shell::series_actions;

const MAX_NAME: usize = 100;
const NOTICE: Duration = Duration::from_millis(500);
const NOTICES: usize = 40;

fn failed(error: &UseError) -> Status {
    Status::failed_precondition(error.to_string())
}

pub(super) async fn get_settings(plugin: &PluginApp) -> Result<GetSettingsResponse, Status> {
    let mut kept = kept::read(&plugin.app, &plugin.id)
        .await
        .map_err(|error| failed(&error))?;
    if let Some(manifest) = window::manifest(&plugin.app, &plugin.id) {
        add_defaults(&manifest.settings, &mut kept.settings.values);
    }
    Ok(GetSettingsResponse {
        settings: kept::settings(&kept.settings.values),
    })
}

pub(super) async fn get_secret(
    plugin: &PluginApp,
    request: GetSecretRequest,
) -> Result<GetSecretResponse, Status> {
    let kept = kept::read(&plugin.app, &plugin.id)
        .await
        .map_err(|error| failed(&error))?;
    Ok(GetSecretResponse {
        secret: kept.settings.secrets.open(&request.name),
    })
}

pub(super) async fn save_settings(
    plugin: &PluginApp,
    request: SaveSettingsRequest,
) -> Result<SaveSettingsResponse, Status> {
    let names = request.settings.iter().map(|setting| &setting.name);
    let mut names = names.chain(request.secrets.iter().map(|secret| &secret.name));
    if names.any(|name| name.is_empty() || name.len() > MAX_NAME) {
        return Err(Status::invalid_argument("a name is empty or too long"));
    }
    let saved = kept::change(&plugin.app, &plugin.id, move |kept| {
        for name in &request.removed {
            kept.settings.values.remove(name);
            kept.settings.secrets.remove(name);
        }
        for (name, value) in request.settings.into_iter().map(kept::value) {
            match value {
                Some(value) => kept.settings.values.insert(name, value),
                None => kept.settings.values.remove(&name),
            };
        }
        for secret in &request.secrets {
            kept.settings.secrets.set(&secret.name, &secret.text)?;
        }
        Ok(())
    });
    saved.await.map_err(|error| failed(&error))?;
    Ok(SaveSettingsResponse {})
}

pub(super) fn set_status(plugin: &PluginApp, request: SetStatusRequest) -> SetStatusResponse {
    let key = Key::new(&plugin.id, &request.source_id);
    let status = StatusEntry {
        text: request.text,
        problem: request.problem,
    };
    plugin.cx().plugins.show_status(&plugin.app, key, status);
    SetStatusResponse {}
}

async fn folder(plugin: &PluginApp, source_id: &str) -> Result<FolderView, Status> {
    let kept = kept::read(&plugin.app, &plugin.id)
        .await
        .map_err(|error| failed(&error))?;
    if !kept.sources.contains_key(source_id) {
        return Err(missing("source"));
    }
    let folders = plugin.folder_views().await?.into_iter();
    folders
        .filter(|folder| !folder.missing && folder.waiting_since.is_none())
        .find(|folder| folder.id == source_id)
        .ok_or_else(|| missing("folder"))
}

pub(super) async fn add_source_image(
    plugin: &PluginApp,
    request: AddSourceImageRequest,
) -> Result<AddSourceImageResponse, Status> {
    let from = files::staged(&plugin.outbox, &request.staged_name)?;
    let folder = folder(plugin, &request.source_id).await?;
    let path = WinPath::parse(&folder.path).map_err(|_| missing("folder"))?;
    let since = iso_utc(now());
    let saved = on_disk(move || files::save_image(&from, &path, &request.file_name));
    let file_name = saved.await?;
    let key = Key::new(&plugin.id, &request.source_id);
    let sources = &plugin.cx().plugins.sources;
    let image = Added {
        label: member_label(std::slice::from_ref(&file_name)),
        since,
        at: Instant::now(),
    };
    sources.lock().added(key, image);
    Ok(AddSourceImageResponse { file_name })
}

impl PluginApp {
    fn unnoticed(&self, key: &Key) -> Vec<Added> {
        let cx = self.cx();
        let mut sources = cx.plugins.sources.lock();
        sources.unnoticed(key, Instant::now())
    }
}

async fn labels_in(plugin: &PluginApp, series: &BatchSummary) -> Result<Vec<String>, Status> {
    let id = BatchId(parse_id(&series.id, SITE).map_err(refused)?);
    let ready = plugin.cx().ready().await;
    let items = plugin.items(&ready, id).await?;
    Ok(items.into_iter().map(|item| item.label).collect())
}

async fn closed_since(
    plugin: &PluginApp,
    folder: &FolderView,
    added: &[Added],
) -> Result<Vec<Closed>, Status> {
    let Some(from) = added.iter().map(|image| image.since.clone()).min() else {
        return Ok(Vec::new());
    };
    let filter = HistoryFilter {
        folder: Some(folder.id.clone()),
        from: Some(from),
        ..HistoryFilter::default()
    };
    let ready = plugin.cx().ready().await;
    let page = ready.store.list_history(ready.scope, filter, None).await;
    let mut found = Vec::new();
    for row in page.map_err(|error| unread(&error))?.rows {
        let labels = labels_in(plugin, &row.summary).await?;
        if let Some(closed_at) = row.summary.closed_at {
            found.push(Closed { closed_at, labels });
        }
    }
    Ok(found)
}

struct Seen {
    folder: FolderView,
    added: Vec<Added>,
    open: Vec<String>,
    closed: Vec<Closed>,
}

impl Seen {
    async fn now(plugin: &PluginApp, key: &Key) -> Result<Self, Status> {
        let folder = folder(plugin, &key.source).await?;
        let added = plugin.unnoticed(key);
        let open = match &folder.open_series {
            Some(series) => labels_in(plugin, series).await?,
            None => Vec::new(),
        };
        let closed = closed_since(plugin, &folder, &added).await?;
        Ok(Self {
            folder,
            added,
            open,
            closed,
        })
    }

    fn has_every_image(&self) -> bool {
        self.added
            .iter()
            .all(|image| self.open.contains(&image.label) || image.is_in(&self.closed))
    }

    fn series_to_finish(&self) -> Option<&BatchSummary> {
        let is_meant = self.added.is_empty()
            || self
                .added
                .iter()
                .any(|image| self.open.contains(&image.label));
        self.folder.open_series.as_ref().filter(|_| is_meant)
    }
}

pub(super) async fn finish_source_series(
    plugin: &PluginApp,
    request: FinishSourceSeriesRequest,
) -> Result<FinishSourceSeriesResponse, Status> {
    let key = Key::new(&plugin.id, &request.source_id);
    for _ in 0..NOTICES {
        let seen = Seen::now(plugin, &key).await?;
        if !seen.has_every_image() {
            tokio::time::sleep(NOTICE).await;
            continue;
        }
        if let Some(series) = seen.series_to_finish() {
            let finished = series_actions::finish_series(&plugin.cx(), &series.id).await;
            finished.map_err(refused)?;
        }
        let cx = plugin.cx();
        cx.plugins.sources.lock().noticed(&key, &seen.added);
        return Ok(FinishSourceSeriesResponse {});
    }
    Err(Status::unavailable("the app has not seen all images yet"))
}
