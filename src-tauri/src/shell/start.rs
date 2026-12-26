use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use arc_swap::ArcSwap;
use mivia_application::network::Network;
use mivia_application::policy::{self, IssueReporting, Policies};
use mivia_application::settings::global_settings;
use mivia_application::setup::SetupDraft;
use mivia_diagnostics::PreviousSession;
use mivia_domain::path::WinPath;
use mivia_os::{SystemClock, WinHttpProxyResolver};
use mivia_ports::auth::ServerOrigin;
use mivia_ports::clock::Clock;
use mivia_ports::ipc::setup::SetupStep;
use mivia_ports::preview::PreviewRenderer;
use mivia_ports::queries::Queries;
use mivia_ports::store::SettingsScope;
use mivia_ports::store::history::Actor;
use mivia_preview::Renderer;
use mivia_server::{ClientRoute, build_clients, user_agent};
use mivia_store::{OpenError, SqliteStore, StoreConfig};
use tauri::async_runtime::spawn;
use tauri::{AppHandle, Manager};

use super::cx::{Cx, Services};
use super::feed::{self, Feed};
use super::launch::Launch;
use super::shutdown::Shutdown;
use super::telemetry::{self, Telemetry};
use super::{
    account, e2e, integration, locale, mark, one_off, pipeline, recovery, setup, tray, update,
    window,
};
use crate::instance;

const BACKGROUND_DELAY: Duration = Duration::from_secs(2);

const LEGACY_BUDGET: Duration = Duration::from_millis(1500);

const DEFAULT_ORIGIN: &str = "https://app.mivia.ai";

pub(super) async fn init(app: AppHandle, shutdown: Arc<Shutdown>, launch: Launch) {
    let (observer, commits) = feed::channel();
    spawn(feed::run(app.clone(), commits));
    let Some(store) = open_store(&launch, Arc::new(observer)).await else {
        app.exit(1);
        return;
    };
    shutdown.attach_store(Arc::clone(&store));
    mark("db_ready");
    e2e::prepare(&app, &store, &launch).await;
    let Some(services) = services(store, &launch) else {
        super::show_start_error();
        app.exit(1);
        return;
    };
    shutdown.attach_services(Arc::clone(&services));
    update::start(&app, &services, shutdown).await;
    telemetry::refresh_gate(&services).await;
    let completed = setup_state(&app.state::<Cx>(), &services).await;
    telemetry::run(&services, &launch, completed);
    let ready = account::compose(&services, launch.minimized, None).await;
    app.state::<Cx>().set(ready);
    show_tray(&app, &services).await;
    one_off::ingest_inbox(&app, &instance::inbox(&launch.data_dir)).await;
    if !completed {
        tray::hide(&app);
        window::open_from_task(&app);
        search_legacy(&app, &services);
    }
    if completed && e2e::cdp_port().is_some() {
        window::open_from_task(&app);
    }
    if matches!(launch.previous, PreviousSession::Unclean { .. }) {
        spawn(check_data(Arc::clone(&services)));
    }
    spawn(background(services, app, completed));
}

async fn open_store(launch: &Launch, observer: Arc<Feed>) -> Option<Arc<SqliteStore>> {
    let path = launch.data_dir.join("mivia.db");
    let open = || SqliteStore::open(&path, StoreConfig::production(), Arc::clone(&observer) as _);
    let log = |error: &OpenError| tracing::error!(?error, "store.openFailed");
    let store = match open().await.inspect_err(log) {
        Ok(store) => store,
        Err(error) => {
            let backups = launch.data_dir.join("backups");
            if !recovery::recover(path.clone(), backups, error).await {
                return None;
            }
            let reopened = open().await.inspect_err(log);
            if reopened.is_err() {
                recovery::show_failed();
            }
            reopened.ok()?
        }
    };
    store.set_actor(Actor {
        windows_user: mivia_os::windows_user().unwrap_or_default(),
        tz: SystemClock.time_zone(),
    });
    Some(Arc::new(store))
}

async fn show_tray(app: &AppHandle, services: &Services) {
    let reporting = services.policies.issue_reporting != Some(IssueReporting::Off);
    let language = locale::language(services.store.as_ref()).await;
    tray::started(app, reporting, language);
    tray::refresh(app).await;
}

async fn setup_state(cx: &Cx, services: &Services) -> bool {
    let completed = global_settings(services.store.as_ref())
        .await
        .is_ok_and(|settings| settings.setup_completed);
    cx.setup_completed.store(completed, Ordering::SeqCst);
    let draft = services
        .store
        .settings(SettingsScope::SetupDraft)
        .await
        .ok()
        .flatten();
    let resumed =
        SetupDraft::parse(draft.as_deref()).filter(|draft| draft.step != SetupStep::Welcome);
    if let Some(draft) = resumed {
        cx.setup.mark_resumed();
        telemetry::restarted(services, draft.step);
    }
    completed
}

async fn check_data(services: Arc<Services>) {
    tokio::time::sleep(BACKGROUND_DELAY).await;
    match services.store.quick_check().await {
        Ok(problems) if problems.is_empty() => tracing::info!("store.checked"),
        Ok(problems) => tracing::error!(?problems, reportable = true, "store.damaged"),
        Err(error) => tracing::warn!(?error, "store.checkFailed"),
    }
}

async fn background(services: Arc<Services>, app: AppHandle, completed: bool) {
    tokio::time::sleep(BACKGROUND_DELAY).await;
    spawn(super::backups::run(app.clone()));
    let ready = app.state::<Cx>().ready().await;
    integration::heal(&services, setup::language(&ready).await).await;
    if completed {
        setup::retry_legacy_stop(&services).await;
    }
}

fn search_legacy(app: &AppHandle, services: &Services) {
    if cfg!(feature = "e2e") || services.policies.legacy_migration == Some(false) {
        return;
    }
    let app = app.clone();
    let exclude = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    spawn(async move {
        let found =
            tokio::task::spawn_blocking(move || mivia_os::find_legacy(&exclude, LEGACY_BUDGET))
                .await;
        let found = found.ok().flatten();
        tracing::info!(found = found.is_some(), "legacy.searched");
        app.state::<Cx>().setup.found_legacy(found);
    });
}

fn origin(policies: &Policies) -> ServerOrigin {
    if let Some(origin) = e2e::origin() {
        return ServerOrigin(origin);
    }
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("MIVIA_SERVER_URL") {
        return ServerOrigin(url);
    }
    ServerOrigin(
        policies
            .server_url
            .clone()
            .unwrap_or_else(|| DEFAULT_ORIGIN.to_owned()),
    )
}

pub(super) fn agent(version: &str) -> String {
    user_agent(version, "10.0", "stable")
}

fn renderer(data_dir: &Path) -> Option<Arc<dyn PreviewRenderer>> {
    let root = WinPath::parse(data_dir.join("previews").to_str()?).ok()?;
    let renderer = Renderer::new(&root, Arc::new(|| Box::new(mivia_os::background_mode()))).ok()?;
    Some(Arc::new(renderer))
}

fn services(store: Arc<SqliteStore>, launch: &Launch) -> Option<Arc<Services>> {
    let values = mivia_os::read_policies(policy::KEY);
    let (policies, ignored) = policy::parse(&values);
    for entry in ignored {
        tracing::warn!(name = %entry.name, hive = ?entry.hive, "policy.ignored");
    }
    tracing::info!(?policies, "policy.effective");
    let clients = build_clients(&agent(&launch.version))
        .inspect_err(|error| tracing::error!(%error, "http.clientsFailed"))
        .ok()?;
    let clients = Arc::new(ArcSwap::from_pointee(clients));
    let origin = origin(&policies);
    let network = Network::new(
        Arc::new(WinHttpProxyResolver::default()),
        Arc::new(ClientRoute(Arc::clone(&clients))),
        origin.0.clone(),
        super::network::inputs(&policies),
    );
    let renderer = renderer(&launch.data_dir)?;
    Some(Arc::new(Services {
        renderer,
        store,
        credentials: pipeline::credentials(),
        clients,
        network: Arc::new(network),
        origin,
        policies,
        policy_rows: policy::rows(&values),
        data_dir: launch.data_dir.clone(),
        version: launch.version.clone(),
        diagnostics: launch.diagnostics.clone(),
        logging: Arc::clone(&launch.logging),
        telemetry: Arc::new(Telemetry::new(
            launch.diagnostics.session_id.clone(),
            launch.diagnostics.install_id.clone(),
        )),
    }))
}
