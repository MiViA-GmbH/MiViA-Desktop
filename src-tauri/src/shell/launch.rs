use std::error::Error;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use mivia_diagnostics::{
    DiagnosticsContext, Logging, PreviousSession, install_panic_hook, previous_session,
    start_logging, write_marker,
};
use tokio::runtime::{Builder, Runtime};

use super::app::{self, Incoming};
use super::shutdown::Shutdown;
use super::{handoff, network};
use crate::instance::Primary;

pub(super) struct Launch {
    pub(super) data_dir: PathBuf,
    pub(super) version: String,
    pub(super) minimized: bool,
    pub(super) diagnostics: DiagnosticsContext,
    pub(super) logging: Arc<Logging>,
    pub(super) previous: PreviousSession,
}

impl Launch {
    fn prepare(data_dir: PathBuf, version: String, minimized: bool) -> io::Result<Self> {
        let logs = data_dir.join("logs");
        let diagnostics = DiagnosticsContext::load(&data_dir, &version)?;
        let previous = previous_session(&logs, mivia_os::boot_time_unix_ms(), &version);
        let logging = Arc::new(start_logging(&logs)?);
        install_panic_hook(logs.clone(), diagnostics.clone(), Arc::clone(&logging));
        write_marker(&logs, &diagnostics)?;
        Ok(Self {
            data_dir,
            version,
            minimized,
            diagnostics,
            logging,
            previous,
        })
    }

    fn log(&self, ignored_args: usize, hardening: Option<&io::Result<()>>) {
        let context = &self.diagnostics;
        tracing::info!(
            session_id = %context.session_id,
            install_id = %context.install_id,
            machine_id = %context.machine_id,
            version = %context.version,
            dev = tauri::is_dev(),
            minimized = self.minimized,
            ignored_args,
            hardened = hardening.map(Result::is_ok),
            "session.start"
        );
        if let PreviousSession::Unclean { started_at_ms } = self.previous {
            tracing::warn!(started_at_ms, "session.unclean");
        }
        if let Some(Err(error)) = hardening {
            tracing::warn!(%error, "process.hardeningFailed");
        }
    }
}

fn runtime() -> io::Result<Runtime> {
    Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(8)
        .thread_keep_alive(Duration::from_secs(5))
        .enable_all()
        .build()
}

pub(super) fn start(
    primary: Primary,
    hardening: Option<&io::Result<()>>,
) -> Result<(), Box<dyn Error>> {
    let data_dir = primary.data_dir.clone();
    let minimized = primary.launch.minimized;
    let ignored_args = primary.launch.ignored.len();
    let handoffs = handoff::serve(primary)?;
    let runtime = runtime()?;
    tauri::async_runtime::set(runtime.handle().clone());
    let tauri_context = tauri::generate_context!();
    let version = tauri_context.package_info().version.to_string();
    let launch = Launch::prepare(data_dir, version, minimized)?;
    launch.log(ignored_args, hardening);
    let shutdown = Arc::new(Shutdown::new(
        runtime,
        Arc::clone(&launch.logging),
        launch.data_dir.join("logs"),
    ));
    let signals = network::watch_system(&shutdown)?;
    let incoming = Incoming { handoffs, signals };
    let app = app::builder(Arc::clone(&shutdown), launch, incoming).build(tauri_context)?;
    app.run(move |_, event| app::on_event(&shutdown, &event));
    Ok(())
}
