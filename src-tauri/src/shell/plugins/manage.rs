use std::path::Path;

use mivia_plugin_host::{CommandTarget, Manifest, ManifestError, PackageError, PluginError};
use mivia_plugin_sdk::Capability;
use mivia_plugin_sdk::v1::Target;
use mivia_plugin_sdk::v1::target::Target as On;
use mivia_ports::ipc::error::{AppError, AppErrorKind};
use mivia_ports::ipc::plugins::{
    PluginCommandView, PluginOffer, PluginStatus, PluginView, PluginsView, RejectedPlugin,
    SourceOffer, SourceView,
};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use super::convert::capped;
use super::fields::{title, views};
use super::kept::{self, Kept, Sealed, Values};
use super::source_state::Key;
use super::{UseError, blocking, language, run_command, window};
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
        UseError::Start(_) | UseError::Task | UseError::Held => "pluginStart",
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

fn view(manifest: &Manifest, language: &str) -> PluginView {
    let series = manifest
        .commands
        .iter()
        .filter(|command| command.target == CommandTarget::Series);
    let offers = manifest.provides.iter();
    let point = Capability::SourceProvide.as_str();
    PluginView {
        id: manifest.id.clone(),
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        capabilities: manifest.capabilities.clone(),
        has_window: manifest.window.is_some(),
        has_settings: !manifest.settings.is_empty(),
        series_commands: series
            .map(|command| PluginCommandView {
                id: command.id.clone(),
                title: title(&command.title, language),
            })
            .collect(),
        sources: offers
            .filter(|offer| offer.point == point)
            .map(|offer| SourceOffer {
                id: offer.id.clone(),
                title: title(&offer.title, language),
                fields: views(&offer.options, &Values::new(), &Sealed::default(), language),
            })
            .collect(),
        status: None,
    }
}

async fn sources(app: &AppHandle, manifest: &Manifest, language: &str) -> Vec<SourceView> {
    let stored = kept::read(app, &manifest.id).await.unwrap_or_default();
    let cx = app.state::<Cx>();
    let entries = stored.sources.into_iter();
    let view = |(folder_id, source): (String, kept::KeptSource)| {
        let offer = manifest
            .provides
            .iter()
            .find(|offer| offer.id == source.provider);
        SourceView {
            plugin_id: manifest.id.clone(),
            title: offer.map_or_else(String::new, |offer| title(&offer.title, language)),
            status: cx
                .plugins
                .status(&Key::new(&manifest.id, &folder_id), language),
            folder_id,
        }
    };
    entries.map(view).collect()
}

fn stopped(plugin: &RejectedPlugin, stored: Kept) -> Vec<SourceView> {
    let folders = stored.sources.into_keys();
    let view = |folder_id| SourceView {
        folder_id,
        plugin_id: plugin.id.clone(),
        title: plugin.id.clone(),
        status: Some(PluginStatus {
            text: None,
            code: Some(plugin.code.clone()),
            problem: true,
        }),
    };
    folders.map(view).collect()
}

pub(crate) async fn list(app: &AppHandle) -> PluginsView {
    let cx = app.state::<Cx>();
    let language = language(app).await;
    let mut listed = PluginsView {
        available: cx.plugins.available,
        rejected: cx.plugins.rejected.lock().clone(),
        ..PluginsView::default()
    };
    for manifest in cx.plugins.installed() {
        let mut plugin = view(&manifest, language);
        let key = Key::new(&manifest.id, "");
        plugin.status = cx.plugins.status(&key, language);
        listed.plugins.push(plugin);
        listed
            .sources
            .extend(sources(app, &manifest, language).await);
    }
    for plugin in &listed.rejected {
        let stored = kept::read(app, &plugin.id).await.unwrap_or_default();
        listed.sources.extend(stopped(plugin, stored));
    }
    listed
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
        plugin: view(&manifest, language(app).await),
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
    cx.plugins.hold(&manifest.id);
    cx.plugins.force_stop(&manifest.id).await;
    let done = blocking(app, move |plugins| {
        let installed = plugins.store.install(&path);
        plugins.refresh();
        installed
    });
    let done = done.await;
    cx.plugins.release_hold(&manifest.id);
    let installed = done.and_then(|manifest| Ok(manifest?)).map_err(failed)?;
    tracing::info!(plugin = %installed.id, version = %installed.version, "plugin.installed");
    Ok(list(app).await)
}

pub(crate) async fn remove(app: &AppHandle, id: String) -> Result<PluginsView, AppError> {
    let cx = app.state::<Cx>();
    window::close(app, &id);
    cx.plugins.hold(&id);
    cx.plugins.force_stop(&id).await;
    tracing::info!(plugin = %id, "plugin.removing");
    let removing = id.clone();
    let done = blocking(app, move |plugins| {
        let removed = plugins.store.remove(&removing);
        plugins.refresh();
        removed.and_then(|()| Ok(plugins.forget(&removing)?))
    });
    let done = done.await;
    cx.plugins.release_hold(&id);
    done.and_then(|removed| Ok(removed?)).map_err(failed)?;
    Ok(list(app).await)
}

pub(crate) async fn open(app: &AppHandle, id: &str) -> Result<(), AppError> {
    window::open(app, id).await.map_err(failed)
}

pub(crate) async fn command(
    app: &AppHandle,
    id: &str,
    command: &str,
    series: String,
) -> Result<Option<String>, AppError> {
    let target = Target {
        target: Some(On::SeriesId(series)),
    };
    let ran = run_command(app, id, command, target).await;
    let language = language(app).await;
    let shown = |text: &str| Some(capped(text)).filter(|text| !text.is_empty());
    match ran {
        Ok(text) => Ok(shown(text.shown(language))),
        Err(error) => {
            let mut text = None;
            if let UseError::Plugin(PluginError::Failed(problem)) = &error {
                text = shown(problem.shown(language));
            }
            let mut failure = failed(error);
            failure.fields = text.map(|text| Box::new([("text".to_owned(), text)].into()));
            Err(failure)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Kept, RejectedPlugin, Sealed, Values, kept::KeptSource, stopped};

    #[test]
    fn the_sources_of_a_refused_plugin_say_why_they_stopped() {
        let source = KeptSource {
            provider: "camera".to_owned(),
            values: Values::new(),
            secrets: Sealed::default(),
        };
        let stored = Kept {
            sources: [("7".to_owned(), source)].into(),
            ..Kept::default()
        };
        let plugin = RejectedPlugin {
            id: "microscope".to_owned(),
            code: "pluginTooOld".to_owned(),
        };
        let views = stopped(&plugin, stored);
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].folder_id, "7");
        let status = views[0].status.as_ref().unwrap();
        assert!(status.problem);
        assert_eq!(status.code.as_deref(), Some("pluginTooOld"));
        assert_eq!(stopped(&plugin, Kept::default()), []);
    }
}
