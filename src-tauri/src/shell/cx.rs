use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use arc_swap::ArcSwap;
use mivia_application::intake::Intake;
use mivia_application::network::Network;
use mivia_application::pipeline::Pipeline;
use mivia_application::policy::Policies;
use mivia_application::report_offer::OfferGate;
use mivia_application::update::Updates;
use mivia_diagnostics::{DiagnosticsContext, Logging};
use mivia_domain::ids::{AccountId, Timestamp};
use mivia_os::SystemClock;
use mivia_ports::auth::{CredentialStore, ServerOrigin};
use mivia_ports::clock::Clock;
use mivia_ports::ipc::error::{AppError, AppErrorKind};
use mivia_ports::ipc::support::PolicyRow;
use mivia_ports::preview::PreviewRenderer;
use mivia_ports::store::AccountScope;
use mivia_server::{ConnectionAuthorizer, HttpClients, HttpServerApi};
use mivia_store::SqliteStore;
use parking_lot::{Mutex, RwLock};
use tauri::async_runtime::JoinHandle;
use tokio::sync::Notify;

use super::plugins::Plugins;
use super::setup::Session;
use super::telemetry::Telemetry;

pub(crate) struct Services {
    pub(crate) renderer: Arc<dyn PreviewRenderer>,
    pub(crate) store: Arc<SqliteStore>,
    pub(crate) credentials: Arc<dyn CredentialStore>,
    pub(crate) clients: Arc<ArcSwap<HttpClients>>,
    pub(crate) network: Arc<Network>,
    pub(crate) origin: ServerOrigin,
    pub(crate) policies: Policies,
    pub(crate) policy_rows: Vec<PolicyRow>,
    pub(crate) data_dir: PathBuf,
    pub(crate) version: String,
    pub(crate) diagnostics: DiagnosticsContext,
    pub(crate) logging: Arc<Logging>,
    pub(crate) telemetry: Arc<Telemetry>,
}

pub(crate) struct Connected {
    pub(crate) pipeline: Arc<Pipeline>,
    pub(crate) authorizer: Arc<ConnectionAuthorizer>,
    pub(crate) api: Arc<HttpServerApi>,
}

pub(crate) struct Ready {
    pub(crate) services: Arc<Services>,
    pub(crate) store: Arc<SqliteStore>,
    pub(crate) scope: AccountScope,
    pub(crate) intake: Option<Arc<Intake>>,
    pub(crate) connected: Option<Connected>,
    pub(crate) tasks: Mutex<Vec<JoinHandle<()>>>,
}

impl Drop for Ready {
    fn drop(&mut self) {
        for task in self.tasks.get_mut().drain(..) {
            task.abort();
        }
    }
}

impl Ready {
    pub(crate) fn without_account(services: Arc<Services>) -> Self {
        Self {
            store: Arc::clone(&services.store),
            services,
            scope: AccountScope(AccountId(0)),
            intake: None,
            connected: None,
            tasks: Mutex::new(Vec::new()),
        }
    }

    pub(crate) fn intake(&self) -> Result<&Intake, AppError> {
        self.intake.as_deref().ok_or_else(|| no_account("intake"))
    }

    pub(crate) fn pipeline(&self) -> Result<&Pipeline, AppError> {
        self.connected
            .as_ref()
            .map(|connected| &*connected.pipeline)
            .ok_or_else(|| no_account("pipeline"))
    }

    pub(crate) fn wake(&self) {
        if let Some(connected) = &self.connected {
            connected.pipeline.wakers.all();
        }
    }

    pub(crate) fn track(&self, task: JoinHandle<()>) {
        self.tasks.lock().push(task);
    }
}

fn no_account(site: &str) -> AppError {
    AppError::new(
        AppErrorKind::NotFound,
        Some("noAccount"),
        "no active account".to_owned(),
        site,
    )
}

pub(crate) fn invalid_id(site: &str) -> AppError {
    AppError::new(
        AppErrorKind::Validation,
        Some("invalidId"),
        "id is not a number".to_owned(),
        site,
    )
}

pub(crate) struct Cx {
    pub(crate) data_dir: PathBuf,
    pub(crate) setup: Session,
    pub(crate) setup_completed: AtomicBool,
    pub(crate) offers: Mutex<OfferGate>,
    pub(crate) report_draft: Mutex<Option<super::support::Draft>>,
    pub(crate) updates: OnceLock<Arc<Updates>>,
    pub(crate) plugins: Arc<Plugins>,
    ready: RwLock<Option<Arc<Ready>>>,
    set: Notify,
}

impl Cx {
    pub(crate) fn new(data_dir: PathBuf, plugins: Arc<Plugins>) -> Self {
        Self {
            data_dir,
            setup: Session::default(),
            setup_completed: AtomicBool::new(false),
            offers: Mutex::new(OfferGate::default()),
            report_draft: Mutex::new(None),
            updates: OnceLock::new(),
            plugins,
            ready: RwLock::new(None),
            set: Notify::new(),
        }
    }

    pub(crate) fn set(&self, ready: Ready) {
        let connected = ready.connected.is_some();
        let previous = self.ready.write().replace(Arc::new(ready));
        drop(previous);
        self.set.notify_waiters();
        if connected && let Some(updates) = self.updates.get().cloned() {
            tauri::async_runtime::spawn(async move { updates.connected().await });
        }
    }

    pub(crate) async fn ready(&self) -> Arc<Ready> {
        loop {
            let notified = self.set.notified();
            if let Some(ready) = self.get() {
                return ready;
            }
            notified.await;
        }
    }

    pub(crate) fn get(&self) -> Option<Arc<Ready>> {
        self.ready.read().clone()
    }

    pub(crate) fn completed(&self) -> bool {
        self.setup_completed.load(Ordering::SeqCst)
    }
}

pub(crate) fn parse_id(text: &str, site: &str) -> Result<i64, AppError> {
    text.parse().map_err(|_| invalid_id(site))
}

pub(crate) fn now() -> Timestamp {
    SystemClock.now()
}
