use std::sync::Arc;
use std::time::Duration;

use mivia_plugin_sdk::Capability;
use mivia_plugin_sdk::v1::target::Target as On;
use mivia_plugin_sdk::v1::{Event, EventKind, Target};
use mivia_ports::ipc::change::Change;
use tauri::{AppHandle, Manager};
use tokio::task::JoinSet;

use super::{Slot, declares};
use crate::shell::cx::Cx;

pub(super) const START_DELAY: Duration = Duration::from_secs(10);
pub(super) const PAUSE: Duration = Duration::from_secs(3);
const LIVE_LIMIT: Duration = Duration::from_secs(10);

pub(crate) async fn run(app: AppHandle) {
    tokio::time::sleep(START_DELAY).await;
    loop {
        let changes = std::mem::take(&mut *app.state::<Cx>().plugins.changes.lock());
        live(&app, &changes).await;
        tokio::time::sleep(PAUSE).await;
        app.state::<Cx>().plugins.wake.notified().await;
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
    let events: Arc<[Event]> = events.into();
    let mut sending = JoinSet::new();
    for (id, slot) in app.state::<Cx>().plugins.slots() {
        sending.spawn(send_live(id, slot, Arc::clone(&events)));
    }
    sending.join_all().await;
}

async fn send_live(id: String, slot: Slot, events: Arc<[Event]>) {
    let Ok(running) = tokio::time::timeout(LIVE_LIMIT, slot.read()).await else {
        tracing::debug!(plugin = %id, "plugin.eventMissed");
        return;
    };
    let Some(plugin) = running.as_ref().filter(|plugin| !plugin.has_ended()) else {
        return;
    };
    for event in events.iter() {
        let allowed = Capability::for_event(event.kind());
        if !allowed.is_some_and(|needed| declares(plugin.manifest(), needed)) {
            continue;
        }
        let sent = tokio::time::timeout(LIVE_LIMIT, plugin.send_event(event.clone())).await;
        if !matches!(sent, Ok(Ok(()))) {
            tracing::debug!(plugin = %id, ?sent, "plugin.eventMissed");
        }
        if sent.is_err() {
            return;
        }
    }
}
