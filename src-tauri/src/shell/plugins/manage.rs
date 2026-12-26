use std::path::Path;

use mivia_domain::naming::Language;
use mivia_plugin_host::{CommandTarget, Manifest, ManifestError, PackageError, PluginError};
use mivia_plugin_sdk::v1::Target;
use mivia_plugin_sdk::v1::target::Target as On;
use mivia_ports::ipc::error::{AppError, AppErrorKind};
use mivia_ports::ipc::plugins::{PluginCommandView, PluginOffer, PluginView, PluginsView};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use super::{UseError, blocking, run_command, window};
use crate::shell::cx::Cx;
use crate::shell::setup;

const SITE: &str = "plugins";
const FILTER: &str = "*.mivia-plugin";

pub(super) const fn package_code(error: &PackageError) -> &'static str {
    match error {
        PackageError::Signature => "pluginSignature",
        PackageError::Manifest(ManifestError::NewerApp(_)) => "pluginNewerApp",
        PackageError::Manifest(ManifestError::OldPlugin(_)) => "pluginTooOld",
        PackageError::OlderVersion(_) => "pluginOlder",
        PackageError::NotInstalled => "pluginNotInstalled",
        PackageError::File(_) | PackageError::OtherPlugin(_) => "pluginChanged",
        PackageError::Manifest(_) | PackageError::NoPackage => "pluginInvalid",
        PackageError::Io(_) => "pluginFiles",
    }
}

fn code(error: &UseError) -> &'static str {
    match error {
        UseError::Package(error) => package_code(error),
        UseError::Start(_) | UseError::Task => "pluginStart",
        UseError::Plugin(_) => "pluginFailed",
    }
}

pub(super) fn failed(error: UseError) -> AppError {
    tracing::warn!(%error, "plugin.failed");
    let mut shown = AppError::new(
        AppErrorKind::Internal,
        Some(code(&error)),
        error.to_string(),
        SITE,
    );
    if let UseError::Plugin(PluginError::Failed(problem)) = error {
        shown.message = problem.shown("en").into();
    }
    shown
}

fn view(manifest: &Manifest, language: Language) -> PluginView {
    let language = match language {
        Language::De => "de",
        Language::En => "en",
    };
    let series = manifest
        .commands
        .iter()
        .filter(|command| command.target == CommandTarget::Series);
    PluginView {
        id: manifest.id.clone(),
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        capabilities: manifest.capabilities.clone(),
        has_window: manifest.window.is_some(),
        series_commands: series
            .map(|command| PluginCommandView {
                id: command.id.clone(),
                title: command
                    .title
                    .get(language)
                    .or_else(|| command.title.get("en"))
                    .cloned()
                    .unwrap_or_default(),
            })
            .collect(),
    }
}

pub(crate) async fn list(cx: &Cx) -> PluginsView {
    let language = setup::language(&*cx.ready().await).await;
    let installed = cx.plugins.installed();
    PluginsView {
        available: cx.plugins.available,
        plugins: installed
            .iter()
            .map(|manifest| view(manifest, language))
            .collect(),
        rejected: cx.plugins.rejected.lock().clone(),
    }
}

pub(crate) async fn pick(app: &AppHandle) -> Result<Option<PluginOffer>, AppError> {
    #[cfg(feature = "e2e")]
    if let Some(path) = crate::shell::e2e::plugin_package() {
        return offer(app, Path::new(&path)).await.map(Some);
    }
    let owner = setup::owner(app);
    let picked =
        tokio::task::spawn_blocking(move || mivia_os::pick_files(owner, ("MiViA plugin", FILTER)));
    let picked = match picked.await {
        Ok(Ok(files)) => files.into_iter().next(),
        Ok(Err(error)) => return Err(failed(PackageError::Io(error).into())),
        Err(_) => return Err(failed(UseError::Task)),
    };
    match picked {
        Some(path) => offer(app, Path::new(&path)).await.map(Some),
        None => Ok(None),
    }
}

async fn offer(app: &AppHandle, path: &Path) -> Result<PluginOffer, AppError> {
    let package = path.to_owned();
    let read = blocking(app, move |plugins| plugins.store.inspect(&package)).await;
    let manifest = read.and_then(|manifest| Ok(manifest?)).map_err(failed)?;
    let cx = app.state::<Cx>();
    let pick_id = Uuid::now_v7().to_string();
    *cx.plugins.offer.lock() = Some((pick_id.clone(), path.to_owned()));
    let installed = cx.plugins.installed();
    let present = installed.iter().find(|present| present.id == manifest.id);
    Ok(PluginOffer {
        pick_id,
        installed_version: present.map(|present| present.version.clone()),
        plugin: view(&manifest, setup::language(&*cx.ready().await).await),
    })
}

pub(crate) async fn install(app: &AppHandle, pick_id: &str) -> Result<PluginsView, AppError> {
    let cx = app.state::<Cx>();
    let offered = cx.plugins.offer.lock().take();
    let (_, path) = offered
        .filter(|(id, _)| id == pick_id)
        .ok_or_else(|| failed(PackageError::NotInstalled.into()))?;
    let package = path.clone();
    let read = blocking(app, move |plugins| plugins.store.inspect(&package)).await;
    let manifest = read.and_then(|manifest| Ok(manifest?)).map_err(failed)?;
    window::close(app, &manifest.id);
    cx.plugins.stop(&manifest.id).await;
    let done = blocking(app, move |plugins| {
        let installed = plugins.store.install(&path);
        plugins.refresh();
        installed
    });
    let installed = done
        .await
        .and_then(|manifest| Ok(manifest?))
        .map_err(failed)?;
    tracing::info!(plugin = %installed.id, version = %installed.version, "plugin.installed");
    Ok(list(&cx).await)
}

pub(crate) async fn remove(app: &AppHandle, id: String) -> Result<PluginsView, AppError> {
    let cx = app.state::<Cx>();
    window::close(app, &id);
    cx.plugins.stop(&id).await;
    tracing::info!(plugin = %id, "plugin.removing");
    let done = blocking(app, move |plugins| {
        let removed = plugins.store.remove(&id);
        plugins.refresh();
        removed
    });
    done.await
        .and_then(|removed| Ok(removed?))
        .map_err(failed)?;
    Ok(list(&cx).await)
}

pub(crate) async fn open(app: &AppHandle, id: &str) -> Result<(), AppError> {
    window::open(app, id).await.map_err(failed)
}

pub(crate) async fn command(
    app: &AppHandle,
    id: &str,
    command: &str,
    series: String,
) -> Result<(), AppError> {
    let target = Target {
        target: Some(On::SeriesId(series)),
    };
    run_command(app, id, command, target).await.map_err(failed)
}
