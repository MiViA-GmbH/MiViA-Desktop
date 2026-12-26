use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use mivia_plugin_host::{Manifest, PackageError};
use mivia_plugin_sdk::v1::target::Target as On;
use mivia_plugin_sdk::v1::{Event, EventKind, Target};
use mivia_ports::ipc::history::HistoryFilter;
use mivia_ports::ipc::views::BatchSummary;
use mivia_ports::queries::Queries;
use mivia_ports::store::AccountScope;
use mivia_ports::time::iso_utc;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::events::{PAUSE, START_DELAY};
use super::kept::DELIVERED;
use super::{UseError, blocking, send_event};
use crate::shell::cx::{Cx, Ready, now};

const RETRY: Duration = Duration::from_mins(5);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Delivered {
    since: String,
    confirmed: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Accounts {
    since: String,
    #[serde(default)]
    accounts: BTreeMap<i64, Delivered>,
}

impl Accounts {
    fn of(&mut self, account: AccountScope) -> &mut Delivered {
        let since = &self.since;
        let new = || Delivered {
            since: since.clone(),
            confirmed: BTreeMap::new(),
        };
        self.accounts.entry(account.0.0).or_insert_with(new)
    }
}

impl Delivered {
    fn is_due(&self, series: &Finished) -> bool {
        series.closed_at >= self.since && !self.confirmed.contains_key(&series.id)
    }

    fn compact(&mut self, seen: &[Finished]) {
        let waiting = seen
            .iter()
            .filter(|series| self.is_due(series))
            .map(|series| &series.closed_at)
            .min();
        let latest = seen.iter().map(|series| &series.closed_at).max();
        if let Some(since) = waiting.or(latest).cloned() {
            self.confirmed.retain(|_, closed_at| *closed_at >= since);
            self.since = since;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Finished {
    id: String,
    closed_at: String,
    ready: bool,
}

impl Finished {
    fn of(summary: BatchSummary) -> Option<Self> {
        let counts = &summary.counts;
        let settled = counts.reports_saved + counts.reports_problem >= counts.reports_total;
        Some(Self {
            ready: !summary.open && counts.active == 0 && settled,
            closed_at: summary.closed_at?,
            id: summary.id,
        })
    }
}

pub(crate) async fn run_deliveries(app: AppHandle) {
    tokio::time::sleep(START_DELAY).await;
    loop {
        let plugins = &app.state::<Cx>().plugins;
        for manifest in plugins.installed() {
            let is_due = manifest.wakes_for(EventKind::SeriesFinished);
            if is_due && plugins.deliveries.lock().begin(&manifest.id) {
                tokio::spawn(deliver_all(app.clone(), manifest));
            }
        }
        tokio::time::sleep(PAUSE).await;
        plugins.wake_deliveries.notified().await;
    }
}

async fn deliver_all(app: AppHandle, manifest: Manifest) {
    let delivered = deliver(&app, &manifest)
        .await
        .inspect_err(|error| tracing::warn!(%error, "plugin.deliveryFailed"))
        .unwrap_or(false);
    let is_asked = app
        .state::<Cx>()
        .plugins
        .deliveries
        .lock()
        .end(&manifest.id);
    if !delivered && !is_asked {
        tokio::time::sleep(RETRY).await;
    }
    if !delivered || is_asked {
        app.state::<Cx>().plugins.wake_deliveries.notify_one();
    }
}

#[derive(Debug, Default)]
pub(super) struct Deliveries(HashMap<String, bool>);

impl Deliveries {
    fn begin(&mut self, id: &str) -> bool {
        let is_free = !self.0.contains_key(id);
        self.0.insert(id.to_owned(), !is_free);
        is_free
    }

    fn end(&mut self, id: &str) -> bool {
        self.0.remove(id).unwrap_or_default()
    }
}

fn state_file(plugins: &super::Plugins, id: &str) -> PathBuf {
    plugins.data_dir(id).join(DELIVERED)
}

async fn load(app: &AppHandle, id: &str) -> Result<Accounts, UseError> {
    let id = id.to_owned();
    let stored = blocking(app, move |plugins| std::fs::read(state_file(plugins, &id))).await?;
    let stored = match stored {
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        stored => Some(stored.map_err(PackageError::Io)?),
    };
    let known = stored.and_then(|bytes| serde_json::from_slice(&bytes).ok());
    Ok(known.unwrap_or_else(|| Accounts {
        since: iso_utc(now()),
        accounts: BTreeMap::new(),
    }))
}

async fn save(app: &AppHandle, id: &str, delivered: &Accounts) -> Result<(), UseError> {
    let id = id.to_owned();
    let bytes = serde_json::to_vec(delivered).map_err(|_| UseError::Task)?;
    let saved = blocking(app, move |plugins| -> io::Result<()> {
        let installed = plugins.installed();
        if !installed.iter().any(|manifest| manifest.id == id) {
            return Ok(());
        }
        let file = state_file(plugins, &id);
        std::fs::create_dir_all(plugins.data_dir(&id))?;
        let next = file.with_extension("next");
        std::fs::write(&next, bytes)?;
        std::fs::rename(next, file)
    });
    Ok(saved.await?.map_err(PackageError::Io)?)
}

async fn seen(ready: &Ready, since: &str) -> Option<Vec<Finished>> {
    let mut seen = Vec::new();
    let mut after = None;
    loop {
        let filter = HistoryFilter {
            from: Some(since.to_owned()),
            ..HistoryFilter::default()
        };
        let page = match ready.store.list_history(ready.scope, filter, after).await {
            Ok(page) => page,
            Err(error) => {
                tracing::warn!(?error, "plugin.historyUnreadable");
                return None;
            }
        };
        let rows = page.rows.into_iter().map(|row| row.summary);
        seen.extend(rows.filter_map(Finished::of));
        after = page.next;
        if after.is_none() {
            seen.sort_by(|a, b| a.closed_at.cmp(&b.closed_at));
            return Some(seen);
        }
    }
}

fn finished(series: &str) -> Event {
    Event {
        kind: EventKind::SeriesFinished.into(),
        target: Some(Target {
            target: Some(On::SeriesId(series.to_owned())),
        }),
    }
}

async fn deliver(app: &AppHandle, manifest: &Manifest) -> Result<bool, UseError> {
    let id = &manifest.id;
    let mut accounts = load(app, id).await?;
    let ready = app.state::<Cx>().ready().await;
    let delivered = accounts.of(ready.scope);
    let Some(seen) = seen(&ready, &delivered.since).await else {
        save(app, id, &accounts).await?;
        return Ok(false);
    };
    let mut complete = true;
    let due: Vec<Finished> = seen
        .iter()
        .filter(|series| series.ready && delivered.is_due(series))
        .cloned()
        .collect();
    for series in due {
        let sent = send_event(app, id, finished(&series.id)).await;
        if app.state::<Cx>().ready().await.scope != ready.scope {
            return Ok(false);
        }
        match sent {
            Ok(()) => {
                let delivered = accounts.of(ready.scope);
                delivered.confirmed.insert(series.id, series.closed_at);
                save(app, id, &accounts).await?;
            }
            Err(error) => {
                tracing::warn!(plugin = %id, series = %series.id, %error, "plugin.eventFailed");
                complete = false;
            }
        }
    }
    accounts.of(ready.scope).compact(&seen);
    save(app, id, &accounts).await?;
    Ok(complete)
}

#[cfg(test)]
mod tests;
