mod act;
mod active;
mod app;
mod convert;
mod copy;
mod deliveries;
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
    Manifest, PackageError, PluginError, PluginStore, Running, StartError, Trust,
};
use mivia_plugin_sdk::Capability;
use mivia_ports::ipc::change::Change;
use mivia_ports::ipc::plugins::RejectedPlugin;
use parking_lot::Mutex;
use tauri::{AppHandle, Manager};
use tokio::sync::{Notify, RwLock};

use super::cx::Cx;
use super::setup;
use active::{release, run_command, send_event, using, within};
use deliveries::Deliveries;
use source_state::Sources;

pub(crate) use deliveries::run_deliveries;
pub(crate) use events::run;
pub(crate) use forms::{add_source, save_settings, save_source, settings, source};
pub(crate) use manage::{command, install, list, open, pick, remove};
pub(crate) use sources::run as run_sources;
pub(crate) use window::{CallFailure, SCHEME, call, closed, serve};

const STOP_ALL: Duration = Duration::from_secs(4);
const IN_USE: Duration = Duration::from_secs(5);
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
    deliveries: Mutex<Deliveries>,
    wake_deliveries: Notify,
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
    #[error("the plugin is being installed or removed")]
    Held,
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
            deliveries: Mutex::default(),
            wake_deliveries: Notify::new(),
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
        self.wake_all();
    }

    fn wake_all(&self) {
        self.wake.notify_one();
        self.wake_deliveries.notify_one();
        self.wake_sources.notify_one();
    }

    pub(crate) fn changed(&self, changes: &[Change]) {
        if self.installed.lock().is_empty() {
            return;
        }
        self.changes.lock().extend_from_slice(changes);
        self.wake_all();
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
        let slot = self.slot(id);
        end(id, &mut *slot.write().await).await;
    }

    async fn stop_unneeded(&self, id: &str, is_needed: impl Fn() -> bool) -> bool {
        let slot = self.slot(id);
        let Ok(mut running) = slot.try_write() else {
            return false;
        };
        if !is_needed() {
            end(id, &mut running).await;
        }
        true
    }

    async fn force_stop(&self, id: &str) {
        let slot = self.slot(id);
        let is_free = tokio::time::timeout(IN_USE, slot.write()).await.is_ok();
        if !is_free && let Some(running) = slot.read().await.as_ref() {
            tracing::warn!(plugin = id, "plugin.killedInUse");
            running.kill();
        }
        self.stop(id).await;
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

async fn end(id: &str, running: &mut Option<Running>) {
    if let Some(running) = running.take() {
        running.stop().await;
        tracing::info!(plugin = id, "plugin.stopped");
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

pub(super) fn declares(manifest: &Manifest, capability: Capability) -> bool {
    manifest.capabilities().contains(&capability)
}

#[cfg(test)]
mod tests {
    use super::Plugins;

    #[tokio::test]
    async fn a_plugin_in_use_is_not_stopped_and_stays_free_for_others() {
        let dir = tempfile::tempdir().unwrap();
        let plugins = Plugins::new(dir.path());
        let slot = plugins.slot("a");
        let used = slot.read().await;
        assert!(!plugins.stop_unneeded("a", || false).await);
        assert!(slot.try_read().is_ok());
        drop(used);
        assert!(plugins.stop_unneeded("a", || false).await);
    }
}
