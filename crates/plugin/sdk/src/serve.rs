use std::io;
use std::path::PathBuf;

use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};
use tonic::Status;
use tonic::transport::Server;

use crate::app::App;
use crate::link;
use crate::plugin::{Plugin, Service};
use crate::start::Start;
use crate::v1::plugin_server::PluginServer;

#[cfg(test)]
mod tests;

const IDENTIFICATION_ONLY: u32 = 0x0001_0000;

#[derive(Clone, Debug)]
pub struct Session {
    pub app: App,
    pub data_dir: PathBuf,
    pub staging_dir: PathBuf,
    pub language: String,
    pub sdk: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CallError {
    #[error("unknown method")]
    UnknownMethod,
    #[error("{0}")]
    InvalidPayload(String),
    #[error("{0}")]
    Failed(String),
}

#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error("this program is started by MiViA Desktop")]
    NotStartedByApp,
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Transport(#[from] tonic::transport::Error),
}

pub async fn run<P: Plugin>(build: impl FnOnce(Session) -> P) -> Result<(), RunError> {
    let start = read_start()?;
    let app = App::new(link::connect(open(&start.app_pipe)?).await?);
    let plugin = build(Session {
        app,
        data_dir: start.data_dir,
        staging_dir: start.staging_dir,
        language: start.language,
        sdk: start.sdk,
    });
    let service = PluginServer::new(Service(plugin));
    let service = service.max_decoding_message_size(link::MAX_MESSAGE_BYTES);
    let router = Server::builder().add_service(service);
    let closed = link::serve(router, open(&start.plugin_pipe)?).await?;
    closed.wait().await;
    Ok(())
}

fn read_start() -> Result<Start, RunError> {
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    serde_json::from_str(&line).map_err(|_| RunError::NotStartedByApp)
}

fn open(name: &str) -> io::Result<NamedPipeClient> {
    ClientOptions::new()
        .security_qos_flags(IDENTIFICATION_ONLY)
        .open(name)
}

impl From<CallError> for Status {
    fn from(error: CallError) -> Self {
        let message = error.to_string();
        match error {
            CallError::UnknownMethod => Self::unimplemented(message),
            CallError::InvalidPayload(_) => Self::invalid_argument(message),
            CallError::Failed(_) => Self::failed_precondition(message),
        }
    }
}
