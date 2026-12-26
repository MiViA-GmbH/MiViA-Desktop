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

const LIVE_KINDS: [EventKind; 6] = [
    EventKind::ConnectionChanged,
    EventKind::SettingsChanged,
    EventKind::ModelsChanged,
    EventKind::FolderChanged,
    EventKind::SeriesChanged,
    EventKind::AttentionNeeded,
];

fn events(change: &Change) -> Vec<Event> {
    let one = |kind: EventKind, target: Option<On>| {
        vec![Event {
            kind: kind.into(),
            target: target.map(|target| Target {
                target: Some(target),
            }),
        }]
    };
    match change {
        Change::Folder { id } => one(EventKind::FolderChanged, Some(On::FolderId(id.clone()))),
        Change::BatchSummary { batch_id, .. }
        | Change::BatchItems { batch_id }
        | Change::Reports { batch_id } => {
            let series = On::SeriesId(batch_id.clone());
            one(EventKind::SeriesChanged, Some(series))
        }
        Change::NeedsAttention => one(EventKind::AttentionNeeded, None),
        Change::Holds => one(EventKind::ConnectionChanged, None),
        Change::Catalogue => one(EventKind::ModelsChanged, None),
        Change::Settings => one(EventKind::SettingsChanged, None),
        Change::All => LIVE_KINDS
            .iter()
            .flat_map(|kind| one(*kind, None))
            .collect(),
        Change::History | Change::OneOff => Vec::new(),
    }
}

async fn live(app: &AppHandle, changes: &[Change]) {
    let mut found: Vec<Event> = Vec::new();
    for event in changes.iter().flat_map(events) {
        if !found.contains(&event) {
            found.push(event);
        }
    }
    let events: Arc<[Event]> = found.into();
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

#[cfg(test)]
mod tests {
    use super::{Change, EventKind, LIVE_KINDS, events};

    #[test]
    fn many_changes_at_once_reach_a_plugin_as_one_event_of_each_kind() {
        let found = events(&Change::All);
        let kinds: Vec<EventKind> = found.iter().map(|event| event.kind()).collect();
        assert_eq!(kinds, LIVE_KINDS);
        assert!(found.iter().all(|event| event.target.is_none()));

        let folder = events(&Change::Folder { id: "7".to_owned() });
        assert_eq!(folder.len(), 1);
        assert!(folder[0].target.is_some());
        assert!(events(&Change::History).is_empty());
    }
}
