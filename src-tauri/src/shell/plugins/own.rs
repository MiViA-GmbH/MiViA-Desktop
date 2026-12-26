use std::time::Duration;

use mivia_domain::path::WinPath;
use mivia_plugin_host::Status;
use mivia_plugin_sdk::v1::{
    AddSourceImageRequest, AddSourceImageResponse, FinishSourceSeriesRequest,
    FinishSourceSeriesResponse, GetSecretRequest, GetSecretResponse, GetSettingsResponse,
    SaveSettingsRequest, SaveSettingsResponse, SetStatusRequest, SetStatusResponse,
};
use mivia_ports::ipc::views::FolderView;

use super::app::{PluginApp, on_disk};
use super::convert::{missing, refused};
use super::source_state::{Key, StatusEntry};
use super::{UseError, files, kept};
use crate::shell::series_actions;

const MAX_NAME: usize = 100;
const NOTICE: Duration = Duration::from_millis(250);
const NOTICES: usize = 80;

fn failed(error: &UseError) -> Status {
    Status::failed_precondition(error.to_string())
}

pub(super) async fn get_settings(plugin: &PluginApp) -> Result<GetSettingsResponse, Status> {
    let kept = kept::read(&plugin.app, &plugin.id)
        .await
        .map_err(|error| failed(&error))?;
    Ok(GetSettingsResponse {
        settings: kept::settings(&kept.values),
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
        secret: kept.secrets.open(&request.name),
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
            kept.values.remove(name);
            kept.secrets.remove(name);
        }
        for (name, value) in request.settings.into_iter().map(kept::value) {
            match value {
                Some(value) => kept.values.insert(name, value),
                None => kept.values.remove(&name),
            };
        }
        for secret in &request.secrets {
            kept.secrets.set(&secret.name, &secret.text)?;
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
    let saved = on_disk(move || files::save_image(&from, &path, &request.file_name));
    let file_name = saved.await?;
    let key = Key::new(&plugin.id, &request.source_id);
    plugin.cx().plugins.sources.lock().added(key);
    Ok(AddSourceImageResponse { file_name })
}

pub(super) async fn finish_source_series(
    plugin: &PluginApp,
    request: FinishSourceSeriesRequest,
) -> Result<FinishSourceSeriesResponse, Status> {
    let key = Key::new(&plugin.id, &request.source_id);
    let added = plugin.cx().plugins.sources.lock().take_added(&key);
    for _ in 0..NOTICES {
        let folder = folder(plugin, &request.source_id).await?;
        let noticed = folder
            .open_series
            .as_ref()
            .map(|series| series.counts.files);
        if noticed.unwrap_or_default() >= added {
            if let Some(series) = folder.open_series {
                let finished = series_actions::finish_series(&plugin.cx(), &series.id).await;
                finished.map_err(refused)?;
            }
            return Ok(FinishSourceSeriesResponse {});
        }
        tokio::time::sleep(NOTICE).await;
    }
    Err(Status::unavailable("the app has not seen all images yet"))
}
