use async_trait::async_trait;
use mivia_ports::server::{ServerApi, ServerVersion};
use mivia_ports::store::StoreExt;
use mivia_ports::telemetry::DeferReason;
use mivia_ports::update::{Activity, UpdateEnv};
use tauri::{AppHandle, Manager};

use crate::shell::cx::{Cx, Ready};

pub(super) struct ShellEnv(pub(super) AppHandle);

#[async_trait]
impl UpdateEnv for ShellEnv {
    async fn server_version(&self) -> Option<ServerVersion> {
        let ready = self.0.state::<Cx>().get()?;
        let connected = ready.connected.as_ref()?;
        let version = connected
            .api
            .version()
            .await
            .inspect_err(|error| tracing::warn!(?error, "update.serverVersionFailed"))
            .ok()?;
        if let Some(intake) = &ready.intake {
            intake.set_upload_cap(version.max_upload_size_mb);
        }
        Some(version)
    }

    async fn activity(&self) -> Activity {
        let busy = match self.0.state::<Cx>().get() {
            Some(ready) => busy_with(&ready).await,
            None => Vec::new(),
        };
        Activity {
            busy,
            user_idle_ms: mivia_os::user_idle_ms()
                .and_then(|ms| i64::try_from(ms).ok())
                .unwrap_or(0),
            accepts_notifications: mivia_os::accepts_notifications(),
        }
    }

    async fn hold_too_old(&self, held: bool) {
        let Some(ready) = self.0.state::<Cx>().get() else {
            return;
        };
        if let Some(connected) = &ready.connected
            && let Err(error) = connected.pipeline.client_too_old(held).await
        {
            tracing::warn!(?error, "update.holdFailed");
        }
    }
}

async fn busy_with(ready: &Ready) -> Vec<DeferReason> {
    let mut busy = Vec::new();
    let connected = ready.connected.as_ref();
    if connected.is_some_and(|connected| connected.pipeline.busy()) {
        busy.push(DeferReason::Upload);
    }
    let scope = ready.scope;
    let open = ready
        .store
        .write(move |tx| tx.intake(scope).open_batches())
        .await;
    if open.is_ok_and(|open| !open.is_empty()) {
        busy.push(DeferReason::OpenBatch);
    }
    busy
}
