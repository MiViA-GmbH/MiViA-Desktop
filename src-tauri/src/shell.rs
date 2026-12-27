pub(crate) mod account;
mod app;
pub(crate) mod backups;
pub(crate) mod cx;

#[cfg_attr(not(feature = "e2e"), path = "shell/e2e_off.rs")]
mod e2e;
mod events;
pub(crate) mod export;
mod feed;
pub(crate) mod folders;
mod handoff;
pub(crate) mod history;
mod intake;
pub(crate) mod integration;
mod launch;
pub(crate) mod locale;
pub(crate) mod network;
pub(crate) mod one_off;
pub(crate) mod open;
mod pipeline;
pub(crate) mod plugins;
pub(crate) mod preview;
pub(crate) mod privacy;
mod recovery;
pub(crate) mod series_actions;
pub(crate) mod setup;
mod shutdown;
pub(crate) mod sign_in;
mod start;
pub(crate) mod support;
pub(crate) mod switch;
pub(crate) mod telemetry;
mod text;
mod tray;
pub(crate) mod update;
pub(crate) mod window;
mod workers;

use std::io;
use std::process::ExitCode;

use crate::instance::Primary;

pub(crate) fn run(primary: Primary, hardening: Option<&io::Result<()>>) -> ExitCode {
    match launch::start(primary, hardening) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "session.startFailed");
            show_start_error();
            ExitCode::FAILURE
        }
    }
}

fn show_start_error() {
    mivia_os::show_error("MiViA Desktop", "MiViA Desktop could not start.");
}

fn mark(name: &str) {
    tracing::info!(target: "perf", ms_since_process_create = mivia_os::process_age_ms(), "{name}");
}
