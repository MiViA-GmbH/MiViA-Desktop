use std::sync::Arc;

use mivia_application::handoff::Handoff;
use mivia_os::SystemSignal;
use tauri::async_runtime::spawn;
use tauri::ipc::Invoke;
use tauri::{App, Manager, RunEvent, Wry};
use tokio::sync::mpsc::{Receiver, UnboundedReceiver};

use super::cx::Cx;
use super::launch::Launch;
use super::shutdown::Shutdown;
use super::{events, handoff, mark, network, plugins, start, tray, window};

pub(super) struct Incoming {
    pub(super) handoffs: Receiver<Handoff>,
    pub(super) signals: UnboundedReceiver<SystemSignal>,
}

pub(super) fn builder(
    shutdown: Arc<Shutdown>,
    launch: Launch,
    incoming: Incoming,
) -> tauri::Builder<Wry> {
    let specta = events::builder();
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(handler(
            specta.invoke_handler(),
            tauri::generate_handler![crate::commands::plugins::plugin_call],
        ))
        .register_asynchronous_uri_scheme_protocol(
            plugins::SCHEME,
            |context, request, responder| plugins::serve(&context, &request, responder),
        )
        .on_window_event(window::on_event)
        .setup(move |app| {
            specta.mount_events(app);
            setup(app, shutdown, launch, incoming)?;
            Ok(())
        })
}

fn handler(
    app: impl Fn(Invoke<Wry>) -> bool + Send + Sync + 'static,
    plugin: impl Fn(Invoke<Wry>) -> bool + Send + Sync + 'static,
) -> impl Fn(Invoke<Wry>) -> bool + Send + Sync + 'static {
    move |invoke| {
        if invoke.message.command() == "plugin_call" {
            plugin(invoke)
        } else {
            app(invoke)
        }
    }
}

fn setup(
    app: &App,
    shutdown: Arc<Shutdown>,
    launch: Launch,
    incoming: Incoming,
) -> tauri::Result<()> {
    let plugins = Arc::new(plugins::Plugins::new(&launch.data_dir));
    shutdown.attach_plugins(Arc::clone(&plugins));
    app.manage(Cx::new(launch.data_dir.clone(), plugins));
    tray::build(app.handle())?;
    mark("tray_ready");
    let handle = || app.handle().clone();
    let data_dir = launch.data_dir.clone();
    spawn(start::init(handle(), shutdown, launch));
    spawn(handoff::receive(handle(), incoming.handoffs, data_dir));
    spawn(network::follow(handle(), incoming.signals));
    spawn(plugins::run(handle()));
    spawn(plugins::run_deliveries(handle()));
    spawn(plugins::run_sources(handle()));
    Ok(())
}

pub(super) fn on_event(shutdown: &Shutdown, event: &RunEvent) {
    if let RunEvent::ExitRequested {
        code: None, api, ..
    } = event
    {
        api.prevent_exit();
    }
    if matches!(event, RunEvent::Exit) {
        if let Err(error) = mivia_os::withdraw_toasts() {
            tracing::debug!(%error, "update.withdrawFailed");
        }
        shutdown.finish();
    }
}
