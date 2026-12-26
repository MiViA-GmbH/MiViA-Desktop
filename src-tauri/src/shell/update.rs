mod env;
mod notifier;
mod plugin;
#[cfg(test)]
mod tests;

use std::fs::File;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use mivia_application::errors::app_error;
use mivia_application::update::{Trigger, UpdateConfig, UpdatePorts, Updates};
use mivia_domain::update::{DOWNLOAD_TIMEOUT_MS, IDLE_RECHECK_MS, MAX_DOWNLOAD_BYTES, Refusal};
use mivia_os::{SignerPin, SystemClock};
use mivia_ports::clock::Clock;
use mivia_ports::ipc::error::{AppError, AppErrorKind};
use mivia_ports::ipc::update::{UpdateSettingsInput, UpdateView};
use tauri::{AppHandle, Manager};

use super::cx::{Cx, Services};
use super::pipeline::SystemIds;
use super::shutdown::Shutdown;
use env::ShellEnv;
use notifier::ShellNotifier;
use plugin::{Endpoints, Keys, Limits, Parts, PluginUpdater};

pub(crate) const STABLE: &str = "https://updates.mivia.ai/stable/latest.json";
pub(crate) const BETA: &str = "https://updates.mivia.ai/beta/latest.json";
pub(crate) const RELEASES: &str = "https://github.com/MiViA-GmbH/MiViA-Desktop/releases/download/";
pub(crate) const SIGNER: SignerPin<'static> = SignerPin {
    organization: mivia_update_sig::SIGNER_ORGANIZATION,
    common_name: mivia_update_sig::SIGNER_COMMON_NAME,
    intermediate_key: mivia_update_sig::SIGNER_INTERMEDIATE_KEY,
};

fn authenticode(file: &File, path: &Path) -> Result<(), Refusal> {
    mivia_os::verify_authenticode(file, path, &SIGNER).map_err(|error| {
        tracing::error!(?error, "update.authenticodeRefused");
        Refusal::Authenticode
    })
}

fn parts(app: &AppHandle, services: &Services, shutdown: Arc<Shutdown>) -> Parts {
    let exiting = app.clone();
    Parts {
        network: Arc::clone(&services.network),
        endpoints: Endpoints {
            stable: STABLE.to_owned(),
            beta: BETA.to_owned(),
        },
        keys: Keys {
            a: mivia_update_sig::KEY_A,
            b: mivia_update_sig::KEY_B,
        },
        dir: services.data_dir.join("updates"),
        limits: Limits {
            max_bytes: MAX_DOWNLOAD_BYTES,
            timeout: Duration::from_millis(u64::try_from(DOWNLOAD_TIMEOUT_MS).unwrap_or(0)),
        },
        signer: Box::new(authenticode),
        before_exit: Arc::new(move || {
            exiting.cleanup_before_exit();
            shutdown.finish();
        }),
    }
}

pub(super) async fn start(app: &AppHandle, services: &Arc<Services>, shutdown: Arc<Shutdown>) {
    if mivia_update_sig::TEST_KEYS {
        tracing::warn!("update.testTrust");
    }
    notifier::register(&services.data_dir);
    let ports = UpdatePorts {
        store: Arc::clone(&services.store) as _,
        clock: Arc::new(SystemClock),
        ids: Arc::new(SystemIds),
        telemetry: Arc::clone(&services.telemetry.sink) as _,
        updater: Arc::new(PluginUpdater::new(
            app.clone(),
            parts(app, services, shutdown),
        )),
        env: Arc::new(ShellEnv(app.clone())),
        notifier: Arc::new(ShellNotifier::new(app, services)),
    };
    let config = UpdateConfig {
        current: services.version.clone(),
        policy: services.policies.auto_update,
        prefix: RELEASES.to_owned(),
    };
    let updates = match Updates::start(ports, config).await {
        Ok(updates) => Arc::new(updates),
        Err(error) => {
            tracing::error!(?error, "update.startFailed");
            return;
        }
    };
    if app.state::<Cx>().updates.set(Arc::clone(&updates)).is_err() {
        return;
    }
    tauri::async_runtime::spawn(schedule(Arc::clone(&updates)));
    tauri::async_runtime::spawn(idle(updates));
}

async fn schedule(updates: Arc<Updates>) {
    let mut trigger = Trigger::Start;
    loop {
        SystemClock.sleep_until(updates.next_check_at()).await;
        if let Err(error) = updates.check(trigger).await {
            tracing::warn!(?error, "update.checkFailed");
        }
        trigger = Trigger::Schedule;
    }
}

async fn idle(updates: Arc<Updates>) {
    let every = Duration::from_millis(u64::try_from(IDLE_RECHECK_MS).unwrap_or(0));
    loop {
        tokio::time::sleep(every).await;
        if let Err(error) = updates.tick().await {
            tracing::warn!(?error, "update.tickFailed");
        }
    }
}

fn updates(cx: &Cx, site: &str) -> Result<Arc<Updates>, AppError> {
    cx.updates.get().cloned().ok_or_else(|| {
        AppError::new(
            AppErrorKind::NotFound,
            Some("updatesNotReady"),
            "updates are not ready".to_owned(),
            site,
        )
    })
}

pub(crate) fn view(cx: &Cx) -> Result<UpdateView, AppError> {
    Ok(updates(cx, "get_update")?.view())
}

pub(crate) async fn check(cx: &Cx) -> Result<UpdateView, AppError> {
    const SITE: &str = "check_for_updates";
    let updates = updates(cx, SITE)?;
    updates
        .check(Trigger::Manual)
        .await
        .map_err(|error| app_error(&error, SITE))
}

pub(crate) async fn install(cx: &Cx) -> Result<UpdateView, AppError> {
    const SITE: &str = "install_update";
    let updates = updates(cx, SITE)?;
    updates
        .install_now()
        .await
        .map_err(|error| app_error(&error, SITE))
}

pub(crate) async fn set(cx: &Cx, input: UpdateSettingsInput) -> Result<UpdateView, AppError> {
    const SITE: &str = "set_update_settings";
    let updates = updates(cx, SITE)?;
    updates
        .set_settings(input)
        .await
        .map_err(|error| app_error(&error, SITE))
}

pub(crate) async fn quit(app: &AppHandle) {
    let ready = app.state::<Cx>().updates.get().cloned();
    if let Some(updates) = ready
        && updates.on_quit().await.unwrap_or(false)
    {
        return;
    }
    app.exit(0);
}

pub(crate) async fn mark_seen(cx: &Cx, clicked: bool) -> Result<(), AppError> {
    const SITE: &str = "mark_update_seen";
    let updates = updates(cx, SITE)?;
    updates
        .mark_seen(clicked)
        .await
        .map_err(|error| app_error(&error, SITE))
}
