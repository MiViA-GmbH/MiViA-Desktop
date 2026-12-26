use std::io;
use std::path::PathBuf;

use mivia_application::handoff::Handoff;
use mivia_ports::telemetry::{HandoffKind, InstanceHandoff};
use tauri::{AppHandle, Manager};
use tokio::sync::mpsc::{Receiver, channel};

use super::cx::Cx;
use super::{one_off, window};
use crate::instance::{self, Primary};

const QUEUE: usize = 64;

pub(super) fn serve(primary: Primary) -> io::Result<Receiver<Handoff>> {
    let (sender, received) = channel(QUEUE);
    primary.serve(sender)?;
    Ok(received)
}

pub(super) async fn receive(app: AppHandle, mut received: Receiver<Handoff>, data_dir: PathBuf) {
    while let Some(handoff) = received.recv().await {
        match handoff {
            Handoff::Wake => {
                tracing::info!("instance.wake");
                record(&app, HandoffKind::Wake).await;
                window::open_from_task(&app);
            }
            Handoff::Spool(id) => {
                record(&app, HandoffKind::Spool).await;
                one_off::ingest(&app, &instance::spool_file(&data_dir, id)).await;
            }
        }
    }
}

async fn record(app: &AppHandle, kind: HandoffKind) {
    let ready = app.state::<Cx>().ready().await;
    let event = InstanceHandoff { kind: Some(kind) };
    ready.services.telemetry.record(event.into());
}
