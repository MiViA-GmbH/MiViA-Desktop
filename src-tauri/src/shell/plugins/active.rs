use std::sync::Arc;
use std::time::Duration;

use mivia_plugin_host::{PackageError, Place, PluginError, Running, start};
use mivia_plugin_sdk::v1::{Event, Problem, ProblemKind, Target, Text};
use tauri::{AppHandle, Manager};
use tokio::sync::{RwLock, RwLockReadGuard};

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

fn is_alive(running: Option<&Running>) -> bool {
    running.is_some_and(|plugin| !plugin.has_ended())
}

async fn started<'a>(
    app: &AppHandle,
    id: &str,
    slot: &'a RwLock<Option<Running>>,
) -> Result<RwLockReadGuard<'a, Option<Running>>, UseError> {
    let running = slot.read().await;
    if is_alive(running.as_ref()) {
        return Ok(running);
    }
    drop(running);
    let mut slot = slot.write().await;
    if !is_alive(slot.as_ref()) {
        if let Some(ended) = slot.take() {
            ended.stop().await;
        }
        if app.state::<Cx>().plugins.is_held(id) {
            return Err(UseError::Held);
        }
        *slot = Some(launch(app, id).await?);
    }
    Ok(slot.downgrade())
}

pub(super) async fn using<T>(
    app: &AppHandle,
    id: &str,
    work: impl AsyncFnOnce(&Running) -> Result<T, PluginError>,
) -> Result<T, UseError> {
    let slot = app.state::<Cx>().plugins.slot(id);
    let running = started(app, id, &slot).await?;
    let plugin = running.as_ref().ok_or(PluginError::Gone)?;
    Ok(work(plugin).await?)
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
) -> Result<Text, UseError> {
    let ran = using(app, id, async |plugin| {
        plugin.run_command(command, target).await
    });
    let ran = ran.await;
    release(app, id);
    ran
}
