use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

use mivia_plugin_host::{Manifest, PluginError, Provided};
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

struct WantedSource {
    key: Key,
    source: KeptSource,
    folder_name: String,
}

impl WantedSource {
    fn start_request(&self) -> StartSourceRequest {
        StartSourceRequest {
            provider: self.source.provider.clone(),
            source_id: self.key.source.clone(),
            name: self.folder_name.clone(),
            options: kept::settings(&self.source.settings.values),
            secrets: self.source.settings.secrets.open_all(),
        }
    }
}

#[derive(Default)]
struct Wanted {
    sources: Vec<WantedSource>,
    unknown_plugins: HashSet<String>,
    active_folders: HashSet<String>,
}

impl Wanted {
    fn source(&self, key: &Key) -> Option<&KeptSource> {
        let found = self.sources.iter().find(|wanted| wanted.key == *key);
        found.map(|wanted| &wanted.source)
    }

    fn may_still_be_wanted(&self, key: &Key) -> bool {
        self.unknown_plugins.contains(&key.plugin) && self.active_folders.contains(&key.source)
    }

    fn is_empty(&self) -> bool {
        self.sources.is_empty() && self.unknown_plugins.is_empty()
    }
}

async fn wanted(app: &AppHandle) -> Option<Wanted> {
    let cx = app.state::<Cx>();
    let ready = cx.ready().await;
    let folders = ready.store.list_folders(ready.scope).await.ok()?.folders;
    let active = folders.iter().filter(|folder| is_active(folder));
    let mut wanted = Wanted {
        active_folders: active.map(|folder| folder.id.clone()).collect(),
        ..Wanted::default()
    };
    for manifest in cx.plugins.installed() {
        if !declares(&manifest, Capability::SourceProvide) {
            continue;
        }
        match kept::read(app, &manifest.id).await {
            Ok(kept) => {
                cx.plugins.sources.lock().readable(&manifest.id);
                let sources = active_sources(&manifest, kept.sources, &folders);
                wanted.sources.extend(sources);
            }
            Err(error) => {
                if cx.plugins.sources.lock().is_newly_unreadable(&manifest.id) {
                    tracing::warn!(plugin = %manifest.id, %error, "plugin.settingsUnreadable");
                }
                if !kept::is_broken(&error) {
                    wanted.unknown_plugins.insert(manifest.id);
                }
            }
        }
    }
    Some(wanted)
}

fn active_sources(
    manifest: &Manifest,
    kept: BTreeMap<String, KeptSource>,
    folders: &[FolderView],
) -> Vec<WantedSource> {
    kept.into_iter()
        .filter_map(|(id, mut source)| {
            let folder = folders.iter().find(|folder| folder.id == id)?;
            if !is_active(folder) {
                return None;
            }
            if let Some(offer) = offer_of(manifest, &source) {
                add_defaults(&offer.options, &mut source.settings.values);
            }
            Some(WantedSource {
                key: Key::new(&manifest.id, &id),
                source,
                folder_name: folder.name.clone(),
            })
        })
        .collect()
}

fn offer_of<'a>(manifest: &'a Manifest, source: &KeptSource) -> Option<&'a Provided> {
    let point = Capability::SourceProvide.as_str();
    let mut offers = manifest.provides.iter();
    offers.find(|offer| offer.point == point && offer.id == source.provider)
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
        if !wanted.may_still_be_wanted(&key) {
            end_if_outdated(app, &key, &started, wanted.source(&key)).await;
        }
    }
    for wanted in &wanted.sources {
        if plugins.is_startable(&wanted.key) {
            start(app, wanted).await;
        }
    }
    !wanted.is_empty()
}

async fn end_if_outdated(
    app: &AppHandle,
    key: &Key,
    started: &Started,
    wanted: Option<&KeptSource>,
) {
    let plugins = &app.state::<Cx>().plugins;
    let pid = plugins.pid(&key.plugin).await;
    if started.is_current(pid, wanted) {
        return;
    }
    plugins.sources.lock().ended(key, Instant::now());
    if pid == Some(started.pid) {
        stop(app, key, &started.with.provider).await;
    } else if wanted.is_some() {
        tracing::warn!(plugin = %key.plugin, "plugin.sourceEnded");
        fail(app, key, Problem::new(ProblemKind::Other, ""));
    }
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

async fn start(app: &AppHandle, wanted: &WantedSource) {
    let key = &wanted.key;
    let request = wanted.start_request();
    let plugins = &app.state::<Cx>().plugins;
    let saved = plugins.starting(key);
    let started = using(app, &key.plugin, async |plugin| {
        within(START_LIMIT, plugin.start_source(request)).await?;
        plugin.pid().ok_or(PluginError::Gone)
    });
    match started.await {
        Ok(pid) => {
            tracing::info!(plugin = %key.plugin, "plugin.sourceStarted");
            let with = wanted.source.clone();
            let at = Instant::now();
            if plugins.started(key, Started { pid, with, at }) {
                plugins.show_status(app, key.clone(), StatusEntry::default());
            }
        }
        Err(error) => {
            tracing::warn!(plugin = %key.plugin, %error, "plugin.sourceFailed");
            plugins.sources.lock().starting.remove(key);
            fail(app, key, problem(error));
            plugins.retry_if_saved(key, saved);
            super::release(app, &key.plugin);
        }
    }
}

fn problem(error: UseError) -> Problem {
    if let UseError::Plugin(PluginError::Failed(problem)) = error {
        problem
    } else {
        Problem::new(ProblemKind::Other, "")
    }
}

async fn stop(app: &AppHandle, key: &Key, provider: &str) {
    let request = StopSourceRequest {
        provider: provider.to_owned(),
        source_id: key.source.clone(),
    };
    let stopped = using(app, &key.plugin, async |plugin| {
        within(STOP_LIMIT, plugin.stop_source(request))
            .await
            .map(drop)
    });
    if let Err(error) = stopped.await {
        tracing::warn!(plugin = %key.plugin, %error, "plugin.sourceNotStopped");
    }
    let plugins = &app.state::<Cx>().plugins;
    plugins.show_status(app, key.clone(), StatusEntry::default());
    super::release(app, &key.plugin);
}
