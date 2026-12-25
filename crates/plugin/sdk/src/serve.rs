use std::future::Future;
use std::io;
use std::path::PathBuf;

use serde_json::Value;
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};
use tonic::transport::Server;
use tonic::{Request, Response, Status};

use crate::app::App;
use crate::link;
use crate::start::{PROTOCOL, Start};
use crate::v1::plugin_server::{Plugin as PluginService, PluginServer};
use crate::v1::{
    CallRequest, CallResponse, Event, HandleEventResponse, RunCommandRequest, RunCommandResponse,
    Target,
};

#[cfg(test)]
mod tests;

const IDENTIFICATION_ONLY: u32 = 0x0001_0000;

#[derive(Clone, Debug)]
pub struct Session {
    pub app: App,
    pub data_dir: PathBuf,
    pub staging_dir: PathBuf,
    pub language: String,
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
    #[error("the app speaks plugin protocol {0}, this plugin {PROTOCOL}")]
    Protocol(u32),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Transport(#[from] tonic::transport::Error),
}

pub trait Plugin: Send + Sync + 'static {
    fn call(
        &self,
        method: &str,
        payload: Value,
    ) -> impl Future<Output = Result<Value, CallError>> + Send;

    fn event(&self, _event: Event) -> impl Future<Output = Result<(), CallError>> + Send {
        std::future::ready(Ok(()))
    }

    fn command(
        &self,
        _command: &str,
        _target: Target,
    ) -> impl Future<Output = Result<(), CallError>> + Send {
        std::future::ready(Err(CallError::UnknownMethod))
    }
}

pub async fn run<P: Plugin>(build: impl FnOnce(Session) -> P) -> Result<(), RunError> {
    let start = read_start()?;
    let app = App::new(link::connect(open(&start.app_pipe)?).await?);
    let plugin = build(Session {
        app,
        data_dir: start.data_dir,
        staging_dir: start.staging_dir,
        language: start.language,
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
    let value: Value = serde_json::from_str(&line).map_err(|_| RunError::NotStartedByApp)?;
    let protocol = value.get("protocol").and_then(Value::as_u64);
    match protocol.and_then(|number| u32::try_from(number).ok()) {
        Some(PROTOCOL) => serde_json::from_value(value).map_err(|_| RunError::NotStartedByApp),
        Some(other) => Err(RunError::Protocol(other)),
        None => Err(RunError::NotStartedByApp),
    }
}

fn open(name: &str) -> io::Result<NamedPipeClient> {
    ClientOptions::new()
        .security_qos_flags(IDENTIFICATION_ONLY)
        .open(name)
}

struct Service<P>(P);

#[tonic::async_trait]
impl<P: Plugin> PluginService for Service<P> {
    async fn call(&self, request: Request<CallRequest>) -> Result<Response<CallResponse>, Status> {
        let request = request.into_inner();
        let payload = serde_json::from_str(&request.payload_json)
            .map_err(|error| Status::invalid_argument(error.to_string()))?;
        let answer = self.0.call(&request.method, payload).await?;
        Ok(Response::new(CallResponse {
            payload_json: answer.to_string(),
        }))
    }

    async fn handle_event(
        &self,
        request: Request<Event>,
    ) -> Result<Response<HandleEventResponse>, Status> {
        self.0.event(request.into_inner()).await?;
        Ok(Response::new(HandleEventResponse {}))
    }

    async fn run_command(
        &self,
        request: Request<RunCommandRequest>,
    ) -> Result<Response<RunCommandResponse>, Status> {
        let request = request.into_inner();
        let target = request.target.unwrap_or_default();
        self.0.command(&request.command, target).await?;
        Ok(Response::new(RunCommandResponse {}))
    }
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
