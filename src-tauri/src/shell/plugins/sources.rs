use std::collections::HashMap;
use std::time::{Duration, Instant};

use mivia_plugin_host::{PluginError, Provided};
use mivia_plugin_sdk::Capability;
use mivia_plugin_sdk::v1::{Problem, ProblemKind, StartSourceRequest, StopSourceRequest};
use mivia_ports::ipc::plugins::PluginStatus;
use mivia_ports::ipc::views::FolderView;
use mivia_ports::queries::Queries;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use super::fields::add_defaults;
use super::kept::{self, KeptSource};
use super::source_state::{Key, Started, StatusEntry};
use super::{Plugins, UseError, declares, using, within};
use crate::shell::cx::Cx;
use crate::shell::events::PluginsChanged;

const TICK: Duration = Duration::from_secs(5);
const START_LIMIT: Duration = Duration::from_mins(1);
const STOP_LIMIT: Duration = Duration::from_secs(10);

impl Plugins {
    pub(super) fn has_running_source(&self, id: &str) -> bool {
        self.sources.lock().is_running(id)
    }

    pub(super) fn hold(&self, id: &str) {
        self.sources.lock().held.insert(id.to_owned());
    }

    pub(super) fn is_held(&self, id: &str) -> bool {
        self.sources.lock().held.contains(id)
    }

    pub(super) fn release_hold(&self, id: &str) {
        let mut sources = self.sources.lock();
        sources.held.remove(id);
        sources.forget(id);
        drop(sources);
        self.wake_all();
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

    fn starting(&self, key: &Key) -> u32 {
        let mut sources = self.sources.lock();
        sources.starting.insert(key.clone());
        sources.times_saved(&key.plugin)
    }

    fn started(&self, key: &Key, started: Started) -> bool {
        let mut sources = self.sources.lock();
        sources.starting.remove(key);
        sources.running.insert(key.clone(), started);
        let status = sources.statuses.get(key);
        status.is_some_and(|status| status.problem.is_some())
    }

    fn running_sources(&self) -> Option<HashMap<Key, Started>> {
        let sources = self.sources.lock();
        (!sources.closing).then(|| sources.running.clone())
    }

    pub(super) fn close_sources(&self) {
        self.sources.lock().closing = true;
    }

    pub(super) fn retry_sources(&self, id: &str) {
        self.sources.lock().try_again(id);
        self.wake_sources.notify_one();
    }

    fn retry_if_saved(&self, key: &Key, before: u32) {
        let mut sources = self.sources.lock();
        if sources.times_saved(&key.plugin) != before {
            sources.waiting.remove(key);
            drop(sources);
            self.wake_sources.notify_one();
        }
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
        for (id, mut source) in kept.unwrap_or_default().sources {
            let folder = folders.iter().find(|folder| folder.id == id);
            if let Some(folder) = folder.filter(|folder| is_active(folder)) {
                let point = Capability::SourceProvide.as_str();
                let mut offers = manifest.provides.iter();
                let is_used =
                    |offer: &&Provided| offer.point == point && offer.id == source.provider;
                if let Some(offer) = offers.find(is_used) {
                    add_defaults(&offer.options, &mut source.values);
                }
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
    for (key, started) in running {
        let pid = plugins.pid(&key.plugin).await;
        let found = wanted.iter().find(|(wanted, ..)| *wanted == key);
        let source = found.map(|(_, source, _)| source);
        if started.is_current(pid, source) {
            continue;
        }
        plugins.sources.lock().ended(&key, Instant::now());
        if pid == Some(started.pid) {
            stop(app, &key).await;
        } else if source.is_some() {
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
    let plugins = &app.state::<Cx>().plugins;
    let saved = plugins.starting(key);
    let started = using(app, &key.plugin, async |plugin| {
        within(START_LIMIT, plugin.start_source(request)).await?;
        plugin.pid().ok_or(PluginError::Gone)
    });
    match started.await {
        Ok(pid) => {
            tracing::info!(plugin = %key.plugin, "plugin.sourceStarted");
            let with = source.clone();
            let at = Instant::now();
            if plugins.started(key, Started { pid, with, at }) {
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
                | UseError::Task
                | UseError::Held => Problem::new(ProblemKind::Other, ""),
            };
            plugins.sources.lock().starting.remove(key);
            fail(app, key, problem);
            plugins.retry_if_saved(key, saved);
            super::release(app, &key.plugin);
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
            within(STOP_LIMIT, plugin.stop_source(request))
                .await
                .map(drop)
        });
        if let Err(error) = stopped.await {
            tracing::warn!(plugin = %key.plugin, %error, "plugin.sourceNotStopped");
        }
    }
    let plugins = &app.state::<Cx>().plugins;
    plugins.show_status(app, key.clone(), StatusEntry::default());
    super::release(app, &key.plugin);
}
