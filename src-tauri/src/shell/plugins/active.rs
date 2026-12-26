use std::sync::Arc;
use std::time::Duration;

use mivia_plugin_host::{PackageError, Place, PluginError, Running, start};
use mivia_plugin_sdk::v1::{Event, Problem, ProblemKind, Target, Text};
use tauri::{AppHandle, Manager};
use tokio::sync::RwLockReadGuard;

use super::app::PluginApp;
use super::{UseError, blocking, language, window};
use crate::shell::cx::Cx;

const EVENT_LIMIT: Duration = Duration::from_mins(10);
const IN_USE_PAUSE: Duration = Duration::from_secs(1);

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

pub(super) async fn using<T>(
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
            if app.state::<Cx>().plugins.is_held(id) {
                return Err(UseError::Held);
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

pub(super) async fn within<T>(
    limit: Duration,
    work: impl Future<Output = Result<T, PluginError>>,
) -> Result<T, PluginError> {
    let late = || {
        let text = Text::new(
            "The plugin did not answer in time.",
            "Das Plugin hat nicht rechtzeitig geantwortet.",
        );
        PluginError::Failed(Problem::new(ProblemKind::Connection, text))
    };
    let answer = tokio::time::timeout(limit, work).await;
    answer.unwrap_or_else(|_| Err(late()))
}

pub(super) fn release(app: &AppHandle, id: &str) {
    let app = app.clone();
    let id = id.to_owned();
    tauri::async_runtime::spawn(async move {
        let plugins = &app.state::<Cx>().plugins;
        let is_needed = || {
            let is_open = app.get_webview_window(&window::label(&id)).is_some();
            is_open || plugins.has_running_source(&id)
        };
        while !plugins.stop_unneeded(&id, is_needed).await {
            tokio::time::sleep(IN_USE_PAUSE).await;
        }
    });
}

pub(super) async fn send_event(app: &AppHandle, id: &str, event: Event) -> Result<(), UseError> {
    let sent = using(app, id, async |plugin| {
        let sent = tokio::time::timeout(EVENT_LIMIT, plugin.send_event(event)).await;
        sent.unwrap_or_else(|_| {
            tracing::warn!(plugin = id, "plugin.eventTimedOut");
            plugin.kill();
            Err(PluginError::Gone)
        })
    });
    let sent = sent.await;
    release(app, id);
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
    release(app, id);
    ran
}
