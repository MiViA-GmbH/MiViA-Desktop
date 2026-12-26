use std::collections::HashMap;
use std::time::{Duration, Instant};

use mivia_plugin_host::PluginError;
use mivia_plugin_sdk::Capability;
use mivia_plugin_sdk::v1::{Problem, ProblemKind, StartSourceRequest, StopSourceRequest};
use mivia_ports::ipc::plugins::PluginStatus;
use mivia_ports::ipc::views::FolderView;
use mivia_ports::queries::Queries;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use super::kept::{self, KeptSource};
use super::source_state::{Key, StatusEntry};
use super::{Plugins, UseError, declares, using};
use crate::shell::cx::Cx;
use crate::shell::events::PluginsChanged;

const TICK: Duration = Duration::from_secs(5);

impl Plugins {
    pub(super) fn has_running_source(&self, id: &str) -> bool {
        self.sources.lock().is_running(id)
    }

    pub(super) fn hold(&self, id: &str) {
        self.sources.lock().held.insert(id.to_owned());
    }

    pub(super) fn release_hold(&self, id: &str) {
        let mut sources = self.sources.lock();
        sources.held.remove(id);
        sources.forget(id);
        drop(sources);
        self.wake_sources.notify_one();
    }

    pub(super) fn status(&self, key: &Key, language: &str) -> Option<PluginStatus> {
        let sources = self.sources.lock();
        sources
            .statuses
            .get(key)
            .map(|status| status.view(language))
    }

    fn is_startable(&self, key: &Key) -> bool {
        let sources = self.sources.lock();
        let is_free = !sources.running.contains_key(key) && !sources.held.contains(&key.plugin);
        is_free && sources.may_start(key, Instant::now())
    }

    fn started(&self, key: &Key, pid: u32) -> bool {
        let mut sources = self.sources.lock();
        sources.running.insert(key.clone(), pid);
        sources.waiting.remove(key);
        sources.restart.remove(key);
        let status = sources.statuses.get(key);
        status.is_some_and(|status| status.problem.is_some())
    }

    fn running_sources(&self) -> Option<HashMap<Key, u32>> {
        let sources = self.sources.lock();
        (!sources.closing).then(|| sources.running.clone())
    }

    fn take_restart(&self, key: &Key) -> bool {
        self.sources.lock().restart.remove(key)
    }

    pub(super) fn close_sources(&self) {
        self.sources.lock().closing = true;
    }

    pub(super) fn retry_sources(&self, id: &str) {
        self.sources.lock().try_again(id);
        self.wake_sources.notify_one();
    }

    pub(super) fn restart_source(&self, id: &str, folder: &str) {
        self.sources.lock().restart.insert(Key::new(id, folder));
        self.wake_sources.notify_one();
    }

    pub(super) fn show_status(&self, app: &AppHandle, key: Key, status: StatusEntry) {
        let before = self.sources.lock().statuses.insert(key, status.clone());
        if before != Some(status)
            && let Err(error) = PluginsChanged.emit(app)
        {
            tracing::warn!(%error, "ipc.emitFailed");
        }
    }
}

pub(crate) async fn run(app: AppHandle) {
    loop {
        let busy = reconcile(&app).await;
        let cx = app.state::<Cx>();
        let woken = cx.plugins.wake_sources.notified();
        if busy {
            drop(tokio::time::timeout(TICK, woken).await);
        } else {
            woken.await;
        }
    }
}

fn is_active(folder: &FolderView) -> bool {
    !folder.paused && !folder.missing && folder.waiting_since.is_none()
}

async fn wanted(app: &AppHandle) -> Option<Vec<(Key, KeptSource, String)>> {
    let cx = app.state::<Cx>();
    let ready = cx.ready().await;
    let folders = ready.store.list_folders(ready.scope).await.ok()?.folders;
    let mut found = Vec::new();
    for manifest in cx.plugins.installed() {
        if !declares(&manifest, Capability::SourceProvide) {
            continue;
        }
        let kept = kept::read(app, &manifest.id).await;
        let kept = kept.inspect_err(|error| tracing::warn!(%error, "plugin.settingsUnreadable"));
        for (id, source) in kept.unwrap_or_default().sources {
            let folder = folders.iter().find(|folder| folder.id == id);
            if let Some(folder) = folder.filter(|folder| is_active(folder)) {
                let key = Key::new(&manifest.id, &id);
                found.push((key, source, folder.name.clone()));
            }
        }
    }
    Some(found)
}

async fn reconcile(app: &AppHandle) -> bool {
    let Some(wanted) = wanted(app).await else {
        return true;
    };
    let plugins = &app.state::<Cx>().plugins;
    let Some(running) = plugins.running_sources() else {
        return false;
    };
    for (key, pid) in running {
        let alive = plugins.pid(&key.plugin).await == Some(pid);
        let is_wanted = wanted.iter().any(|(wanted, ..)| *wanted == key);
        let is_changed = plugins.take_restart(&key);
        if alive && is_wanted && !is_changed {
            continue;
        }
        plugins.sources.lock().running.remove(&key);
        if alive {
            stop(app, &key).await;
        } else if is_wanted {
            tracing::warn!(plugin = %key.plugin, "plugin.sourceEnded");
            fail(app, &key, Problem::new(ProblemKind::Other, ""));
        }
    }
    for (key, source, name) in &wanted {
        if plugins.is_startable(key) {
            start(app, key, source, name).await;
        }
    }
    !wanted.is_empty()
}

fn fail(app: &AppHandle, key: &Key, problem: Problem) {
    let plugins = &app.state::<Cx>().plugins;
    let kind = problem.kind();
    plugins.sources.lock().failed(key, kind, Instant::now());
    let status = StatusEntry {
        text: None,
        problem: Some(problem),
    };
    plugins.show_status(app, key.clone(), status);
}

async fn start(app: &AppHandle, key: &Key, source: &KeptSource, name: &str) {
    let request = StartSourceRequest {
        provider: source.provider.clone(),
        source_id: key.source.clone(),
        name: name.to_owned(),
        options: kept::settings(&source.values),
        secrets: source.secrets.open_all(),
    };
    let started = using(app, &key.plugin, async |plugin| {
        plugin.start_source(request).await?;
        plugin.pid().ok_or(PluginError::Gone)
    });
    match started.await {
        Ok(pid) => {
            tracing::info!(plugin = %key.plugin, "plugin.sourceStarted");
            let plugins = &app.state::<Cx>().plugins;
            if plugins.started(key, pid) {
                plugins.show_status(app, key.clone(), StatusEntry::default());
            }
        }
        Err(error) => {
            tracing::warn!(plugin = %key.plugin, %error, "plugin.sourceFailed");
            let problem = match error {
                UseError::Plugin(PluginError::Failed(problem)) => problem,
                UseError::Plugin(_)
                | UseError::Package(_)
                | UseError::Start(_)
                | UseError::Task => Problem::new(ProblemKind::Other, ""),
            };
            fail(app, key, problem);
            super::release(app, &key.plugin).await;
        }
    }
}

async fn stop(app: &AppHandle, key: &Key) {
    let request = |provider: String| StopSourceRequest {
        provider,
        source_id: key.source.clone(),
    };
    let kept = kept::read(app, &key.plugin).await.unwrap_or_default();
    if let Some(source) = kept.sources.get(&key.source) {
        let request = request(source.provider.clone());
        let stopped = using(app, &key.plugin, async |plugin| {
            plugin.stop_source(request).await.map(drop)
        });
        if let Err(error) = stopped.await {
            tracing::warn!(plugin = %key.plugin, %error, "plugin.sourceNotStopped");
        }
    }
    let plugins = &app.state::<Cx>().plugins;
    plugins.show_status(app, key.clone(), StatusEntry::default());
    super::release(app, &key.plugin).await;
}
