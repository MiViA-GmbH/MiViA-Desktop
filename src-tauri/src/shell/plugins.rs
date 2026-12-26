mod act;
mod app;
mod convert;
mod copy;
mod events;
mod fields;
mod files;
mod forms;
mod kept;
mod manage;
mod own;
mod own_files;
mod read;
mod results;
mod source_state;
mod sources;
mod window;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use mivia_domain::naming::Language;
use mivia_plugin_host::{
    Manifest, PackageError, Place, PluginError, PluginStore, Running, StartError, Trust, start,
};
use mivia_plugin_sdk::Capability;
use mivia_plugin_sdk::v1::{Event, Target};
use mivia_ports::ipc::change::Change;
use mivia_ports::ipc::plugins::RejectedPlugin;
use parking_lot::Mutex;
use tauri::{AppHandle, Manager};
use tokio::sync::{Notify, RwLock, RwLockReadGuard};

use super::cx::Cx;
use super::setup;
use app::PluginApp;
use source_state::Sources;

pub(crate) use events::run;
pub(crate) use forms::{add_source, save_settings, save_source, settings, source};
pub(crate) use manage::{command, install, list, open, pick, remove};
pub(crate) use sources::run as run_sources;
pub(crate) use window::{CallFailure, SCHEME, call, closed, serve};

const STOP_ALL: Duration = Duration::from_secs(4);
const SUPPORTED: &[Capability] = &[
    Capability::AppRead,
    Capability::AccountRead,
    Capability::FoldersRead,
    Capability::ModelsRead,
    Capability::SeriesRead,
    Capability::ResultsRead,
    Capability::ImagesRead,
    Capability::ReportsRead,
    Capability::ImagesSave,
    Capability::SeriesControl,
    Capability::ReportsCreate,
    Capability::FoldersControl,
    Capability::AppNotify,
    Capability::AppOpen,
    Capability::UiWindow,
    Capability::UiCommand,
    Capability::SettingsOwn,
    Capability::StatusShow,
    Capability::SourceProvide,
];

type Slot = Arc<RwLock<Option<Running>>>;

pub(crate) struct Plugins {
    store: PluginStore,
    data: PathBuf,
    available: bool,
    installed: Mutex<Vec<Manifest>>,
    rejected: Mutex<Vec<RejectedPlugin>>,
    slots: Mutex<HashMap<String, Slot>>,
    offer: Mutex<Option<(String, PathBuf)>>,
    changes: Mutex<Vec<Change>>,
    wake: Notify,
    keeping: Mutex<()>,
    sources: Mutex<Sources>,
    wake_sources: Notify,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum UseError {
    #[error(transparent)]
    Package(#[from] PackageError),
    #[error(transparent)]
    Start(#[from] StartError),
    #[error("{0:?}")]
    Plugin(PluginError),
    #[error("the task ended early")]
    Task,
}

impl From<PluginError> for UseError {
    fn from(error: PluginError) -> Self {
        Self::Plugin(error)
    }
}

fn key() -> String {
    #[cfg(debug_assertions)]
    if let Ok(key) = std::env::var("MIVIA_PLUGIN_KEY") {
        return key;
    }
    mivia_update_sig::PLUGIN_KEY.to_owned()
}

impl Plugins {
    pub(crate) fn new(data_dir: &std::path::Path) -> Self {
        let key = key();
        let available = !key.is_empty();
        let trust = Trust {
            key,
            authenticode: !cfg!(any(debug_assertions, feature = "e2e")),
        };
        let plugins = Self {
            store: PluginStore::new(data_dir.join("plugins"), trust, SUPPORTED),
            data: data_dir.join("plugin-data"),
            available,
            installed: Mutex::new(Vec::new()),
            rejected: Mutex::new(Vec::new()),
            slots: Mutex::new(HashMap::new()),
            offer: Mutex::new(None),
            changes: Mutex::new(Vec::new()),
            wake: Notify::new(),
            keeping: Mutex::new(()),
            sources: Mutex::default(),
            wake_sources: Notify::new(),
        };
        plugins.refresh();
        plugins
    }

    pub(super) fn refresh(&self) {
        if !self.available {
            return;
        }
        let found = self.store.list().unwrap_or_else(|error| {
            tracing::warn!(%error, "plugin.listFailed");
            Vec::new()
        });
        let mut installed = Vec::new();
        let mut rejected = Vec::new();
        for plugin in found {
            match plugin.state {
                Ok(manifest) => installed.push(manifest),
                Err(error) => {
                    tracing::warn!(plugin = %plugin.id, %error, "plugin.rejected");
                    rejected.push(RejectedPlugin {
                        id: plugin.id,
                        code: manage::package_code(&error).to_owned(),
                    });
                }
            }
        }
        *self.installed.lock() = installed;
        *self.rejected.lock() = rejected;
        self.wake.notify_one();
        self.wake_sources.notify_one();
    }

    pub(crate) fn changed(&self, changes: &[Change]) {
        if self.installed.lock().is_empty() {
            return;
        }
        self.changes.lock().extend_from_slice(changes);
        self.wake.notify_one();
        self.wake_sources.notify_one();
    }

    pub(super) fn installed(&self) -> Vec<Manifest> {
        self.installed.lock().clone()
    }

    fn slot(&self, id: &str) -> Slot {
        let mut slots = self.slots.lock();
        Arc::clone(slots.entry(id.to_owned()).or_default())
    }

    fn slots(&self) -> Vec<(String, Slot)> {
        let slots = self.slots.lock();
        slots
            .iter()
            .map(|(id, slot)| (id.clone(), Arc::clone(slot)))
            .collect()
    }

    pub(super) fn data_dir(&self, id: &str) -> PathBuf {
        self.data.join(id)
    }

    async fn pid(&self, id: &str) -> Option<u32> {
        let slot = self.slot(id);
        let running = slot.read().await;
        let plugin = running.as_ref().filter(|plugin| !plugin.has_ended())?;
        plugin.pid()
    }

    async fn stop(&self, id: &str) {
        let running = self.slot(id).write().await.take();
        if let Some(running) = running {
            running.stop().await;
            tracing::info!(plugin = id, "plugin.stopped");
        }
    }

    pub(crate) async fn stop_all(&self) {
        self.close_sources();
        let stopping = async {
            for (id, _) in self.slots() {
                self.stop(&id).await;
            }
        };
        if tokio::time::timeout(STOP_ALL, stopping).await.is_err() {
            tracing::warn!("plugin.stopTimedOut");
        }
    }
}

async fn language(app: &AppHandle) -> &'static str {
    let ready = app.state::<Cx>().ready().await;
    match setup::language(&ready).await {
        Language::De => "de",
        Language::En => "en",
    }
}

pub(super) async fn blocking<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce(&Plugins) -> T + Send + 'static,
) -> Result<T, UseError> {
    let app = app.clone();
    tokio::task::spawn_blocking(move || work(&app.state::<Cx>().plugins))
        .await
        .map_err(|_| UseError::Task)
}

async fn launch(app: &AppHandle, id: &str) -> Result<Running, UseError> {
    let name = id.to_owned();
    let opened = blocking(app, move |plugins| -> Result<_, PackageError> {
        let verified = plugins.store.open(&name)?;
        let own = plugins.data_dir(&name);
        Ok((verified, own))
    });
    let (verified, own) = opened.await??;
    let language = language(app).await;
    let service = PluginApp::new(app.clone(), id.to_owned(), &own);
    let place = Place {
        data_dir: own.join("files"),
        inbox_dir: own.join("inbox"),
        outbox_dir: own.join("outbox"),
        language: language.to_owned(),
    };
    let running = start(verified, &place, Arc::new(service)).await?;
    tracing::info!(plugin = id, version = %running.manifest().version, "plugin.started");
    Ok(running)
}

async fn using<T>(
    app: &AppHandle,
    id: &str,
    work: impl AsyncFnOnce(&Running) -> Result<T, PluginError>,
) -> Result<T, UseError> {
    let slot = app.state::<Cx>().plugins.slot(id);
    let ready = |slot: &Option<Running>| slot.as_ref().is_some_and(|plugin| !plugin.has_ended());
    let mut guard = slot.read().await;
    if !ready(&guard) {
        drop(guard);
        let mut starting = slot.write().await;
        if !ready(&starting) {
            if let Some(ended) = starting.take() {
                ended.stop().await;
            }
            *starting = Some(launch(app, id).await?);
        }
        guard = tokio::sync::RwLockWriteGuard::downgrade(starting);
    }
    let running: RwLockReadGuard<'_, Option<Running>> = guard;
    match running.as_ref() {
        Some(running) => Ok(work(running).await?),
        None => Err(PluginError::Gone.into()),
    }
}

async fn release(app: &AppHandle, id: &str) {
    let plugins = &app.state::<Cx>().plugins;
    let is_open = app.get_webview_window(&window::label(id)).is_some();
    if !is_open && !plugins.has_running_source(id) {
        plugins.stop(id).await;
    }
}

pub(super) async fn send_event(app: &AppHandle, id: &str, event: Event) -> Result<(), UseError> {
    let sent = using(app, id, async |plugin| plugin.send_event(event).await).await;
    release(app, id).await;
    sent
}

pub(super) async fn run_command(
    app: &AppHandle,
    id: &str,
    command: &str,
    target: Target,
) -> Result<(), UseError> {
    let ran = using(app, id, async |plugin| {
        plugin.run_command(command, target).await.map(drop)
    });
    let ran = ran.await;
    release(app, id).await;
    ran
}

pub(super) fn declares(manifest: &Manifest, capability: Capability) -> bool {
    manifest.capabilities().contains(&capability)
}
