use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use mivia_plugin_host::Manifest;
use mivia_plugin_sdk::Capability;
use mivia_plugin_sdk::v1::target::Target as On;
use mivia_plugin_sdk::v1::{Event, EventKind, Target};
use mivia_ports::ipc::change::Change;
use mivia_ports::ipc::history::HistoryFilter;
use mivia_ports::ipc::views::BatchSummary;
use mivia_ports::queries::Queries;
use mivia_ports::time::iso_utc;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::kept::DELIVERED;
use super::{UseError, blocking, declares, send_event};
use crate::shell::cx::{Cx, now};

const START_DELAY: Duration = Duration::from_secs(10);
const PAUSE: Duration = Duration::from_secs(3);
const RETRY: Duration = Duration::from_mins(5);
const EVENT_LIMIT: Duration = Duration::from_mins(10);
const LIVE_LIMIT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Delivered {
    since: String,
    confirmed: BTreeMap<String, String>,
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

pub(crate) async fn run(app: AppHandle) {
    tokio::time::sleep(START_DELAY).await;
    let mut failed = false;
    loop {
        let changes = std::mem::take(&mut *app.state::<Cx>().plugins.changes.lock());
        live(&app, &changes).await;
        failed = !finished(&app).await || failed && changes.is_empty();
        tokio::time::sleep(PAUSE).await;
        let cx = app.state::<Cx>();
        if failed {
            drop(tokio::time::timeout(RETRY, cx.plugins.wake.notified()).await);
        } else {
            cx.plugins.wake.notified().await;
        }
    }
}

fn target(change: &Change) -> Option<(EventKind, Option<Target>)> {
    let on = |target: On| {
        Some(Target {
            target: Some(target),
        })
    };
    match change {
        Change::Folder { id } => Some((EventKind::FolderChanged, on(On::FolderId(id.clone())))),
        Change::BatchSummary { batch_id, .. }
        | Change::BatchItems { batch_id }
        | Change::Reports { batch_id } => {
            Some((EventKind::SeriesChanged, on(On::SeriesId(batch_id.clone()))))
        }
        Change::NeedsAttention => Some((EventKind::AttentionNeeded, None)),
        Change::Holds => Some((EventKind::ConnectionChanged, None)),
        Change::Catalogue => Some((EventKind::ModelsChanged, None)),
        Change::Settings => Some((EventKind::SettingsChanged, None)),
        Change::History | Change::OneOff | Change::All => None,
    }
}

async fn live(app: &AppHandle, changes: &[Change]) {
    let mut events: Vec<Event> = Vec::new();
    for (kind, target) in changes.iter().filter_map(target) {
        let event = Event {
            kind: kind.into(),
            target,
        };
        if !events.contains(&event) {
            events.push(event);
        }
    }
    for (id, slot) in app.state::<Cx>().plugins.slots() {
        let running = slot.read().await;
        let Some(plugin) = running.as_ref().filter(|plugin| !plugin.has_ended()) else {
            continue;
        };
        for event in &events {
            let allowed = Capability::for_event(event.kind());
            if !allowed.is_some_and(|needed| declares(plugin.manifest(), needed)) {
                continue;
            }
            let sent = tokio::time::timeout(LIVE_LIMIT, plugin.send_event(event.clone())).await;
            if !matches!(sent, Ok(Ok(()))) {
                tracing::debug!(plugin = %id, ?sent, "plugin.eventMissed");
            }
        }
    }
}

async fn finished(app: &AppHandle) -> bool {
    let mut delivered = true;
    for manifest in app.state::<Cx>().plugins.installed() {
        if manifest.wakes_for(EventKind::SeriesFinished) {
            delivered &= deliver(app, &manifest)
                .await
                .inspect_err(|error| tracing::warn!(%error, "plugin.deliveryFailed"))
                .unwrap_or(false);
        }
    }
    delivered
}

fn state_file(plugins: &super::Plugins, id: &str) -> PathBuf {
    plugins.data_dir(id).join(DELIVERED)
}

async fn load(app: &AppHandle, id: &str) -> Result<Delivered, UseError> {
    let id = id.to_owned();
    let stored = blocking(app, move |plugins| std::fs::read(state_file(plugins, &id))).await?;
    let known = stored
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    Ok(known.unwrap_or_else(|| Delivered {
        since: iso_utc(now()),
        confirmed: BTreeMap::new(),
    }))
}

async fn save(app: &AppHandle, id: &str, delivered: &Delivered) -> Result<(), UseError> {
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
    Ok(saved.await?.map_err(mivia_plugin_host::PackageError::Io)?)
}

async fn seen(app: &AppHandle, since: &str) -> Vec<Finished> {
    let ready = app.state::<Cx>().ready().await;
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
                return Vec::new();
            }
        };
        let rows = page.rows.into_iter().map(|row| row.summary);
        seen.extend(rows.filter_map(Finished::of));
        after = page.next;
        if after.is_none() {
            seen.sort_by(|a, b| a.closed_at.cmp(&b.closed_at));
            return seen;
        }
    }
}

async fn deliver(app: &AppHandle, manifest: &Manifest) -> Result<bool, UseError> {
    let id = &manifest.id;
    let mut delivered = load(app, id).await?;
    let seen = seen(app, &delivered.since).await;
    let mut complete = true;
    let due: Vec<Finished> = seen
        .iter()
        .filter(|series| series.ready && delivered.is_due(series))
        .cloned()
        .collect();
    for series in due {
        let event = Event {
            kind: EventKind::SeriesFinished.into(),
            target: Some(Target {
                target: Some(On::SeriesId(series.id.clone())),
            }),
        };
        match tokio::time::timeout(EVENT_LIMIT, send_event(app, id, event)).await {
            Ok(Ok(())) => {
                delivered.confirmed.insert(series.id, series.closed_at);
                save(app, id, &delivered).await?;
            }
            Ok(Err(error)) => {
                tracing::warn!(plugin = %id, series = %series.id, %error, "plugin.eventFailed");
                complete = false;
            }
            Err(_) => {
                tracing::warn!(plugin = %id, series = %series.id, "plugin.eventTimedOut");
                complete = false;
            }
        }
    }
    delivered.compact(&seen);
    save(app, id, &delivered).await?;
    Ok(complete)
}

#[cfg(test)]
mod tests {
    use super::{Delivered, Finished};

    fn series(id: &str, closed_at: &str, ready: bool) -> Finished {
        Finished {
            id: id.to_owned(),
            closed_at: closed_at.to_owned(),
            ready,
        }
    }

    #[test]
    fn an_unfinished_or_unconfirmed_series_keeps_its_place() {
        let mut delivered = Delivered {
            since: "2026-01-01".to_owned(),
            ..Delivered::default()
        };
        let seen = [
            series("1", "2026-01-02", true),
            series("2", "2026-01-03", false),
            series("3", "2026-01-04", true),
        ];
        for id in [0, 2] {
            let done: &Finished = &seen[id];
            delivered
                .confirmed
                .insert(done.id.clone(), done.closed_at.clone());
        }
        delivered.compact(&seen);
        assert_eq!(delivered.since, "2026-01-03");
        assert_eq!(delivered.confirmed.keys().collect::<Vec<_>>(), ["3"]);
        assert!(delivered.is_due(&seen[1]));
        assert!(!delivered.is_due(&seen[0]));
        assert!(!delivered.is_due(&seen[2]));
    }

    #[test]
    fn when_all_is_delivered_only_the_latest_moment_is_kept() {
        let mut delivered = Delivered {
            since: "2026-01-01".to_owned(),
            ..Delivered::default()
        };
        let seen = [
            series("1", "2026-01-02", true),
            series("2", "2026-01-03", true),
        ];
        for done in &seen {
            delivered
                .confirmed
                .insert(done.id.clone(), done.closed_at.clone());
        }
        delivered.compact(&seen);
        assert_eq!(delivered.since, "2026-01-03");
        assert_eq!(delivered.confirmed.len(), 1);
        assert!(!delivered.is_due(&seen[1]));
        assert!(delivered.is_due(&series("9", "2026-01-03", true)));
        delivered.compact(&[]);
        assert_eq!(delivered.since, "2026-01-03");
    }
}
