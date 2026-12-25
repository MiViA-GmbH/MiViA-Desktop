use std::io;
use std::os::windows::io::AsHandle;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use mivia_os::{ProcessJob, create_async_pipe, current_user_sid, pipe_client};
use mivia_plugin_sdk::v1::CallRequest;
use mivia_plugin_sdk::v1::app_server::AppServer;
use mivia_plugin_sdk::v1::plugin_client::PluginClient;
use mivia_plugin_sdk::{PROTOCOL, Start, link};
use mivia_ports::plugin::{PluginApp, PluginError};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::NamedPipeServer;
use tokio::process::{Child, ChildStderr, Command};
use tonic::transport::{Channel, Server};
use tonic::{Code, Status};

use crate::app::AppService;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const START_TIMEOUT: Duration = Duration::from_secs(15);
const STOP_TIMEOUT: Duration = Duration::from_secs(5);
const LOGGED_CHARS: usize = 2000;

#[derive(Clone, Debug)]
pub struct Launch {
    pub id: String,
    pub exe: PathBuf,
    pub data_dir: PathBuf,
    pub staging_dir: PathBuf,
    pub language: String,
}

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Transport(#[from] tonic::transport::Error),
    #[error("the plugin ended while starting")]
    Ended,
    #[error("the plugin did not connect in time")]
    Timeout,
    #[error("another process connected in place of the plugin")]
    Stranger,
}

pub struct Running {
    client: PluginClient<Channel>,
    child: Child,
    _job: ProcessJob,
}

struct Pipes {
    plugin: NamedPipeServer,
    app: NamedPipeServer,
}

pub async fn start(launch: &Launch, app: Arc<dyn PluginApp>) -> Result<Running, StartError> {
    let (pipes, line) = prepare(launch)?;
    let mut child = spawn(launch)?;
    let pid = child.id().ok_or(StartError::Ended)?;
    let job = ProcessJob::new()?;
    job.assign(pid)?;
    if let Some(stderr) = child.stderr.take() {
        tokio::spawn(log_output(launch.id.clone(), stderr));
    }
    let mut stdin = child.stdin.take().ok_or(StartError::Ended)?;
    stdin.write_all(&line).await?;
    drop(stdin);
    let client = tokio::select! {
        linked = tokio::time::timeout(START_TIMEOUT, join(pipes, pid, app)) => {
            linked.map_err(|_| StartError::Timeout)??
        }
        _ = child.wait() => return Err(StartError::Ended),
    };
    Ok(Running {
        client,
        child,
        _job: job,
    })
}

fn prepare(launch: &Launch) -> Result<(Pipes, Vec<u8>), StartError> {
    let sid = current_user_sid()?;
    let plugin_pipe = pipe_name()?;
    let app_pipe = pipe_name()?;
    let pipes = Pipes {
        plugin: create_async_pipe(&plugin_pipe, &sid)?,
        app: create_async_pipe(&app_pipe, &sid)?,
    };
    let start = Start {
        protocol: PROTOCOL,
        plugin_pipe,
        app_pipe,
        data_dir: launch.data_dir.clone(),
        staging_dir: launch.staging_dir.clone(),
        language: launch.language.clone(),
    };
    let mut line = serde_json::to_vec(&start).map_err(io::Error::from)?;
    line.push(b'\n');
    Ok((pipes, line))
}

fn pipe_name() -> io::Result<String> {
    let mut random = [0_u8; 16];
    getrandom::fill(&mut random).map_err(io::Error::other)?;
    let number = u128::from_le_bytes(random);
    Ok(format!(r"\\.\pipe\ai.mivia.desktop.plugin-{number:032x}"))
}

fn spawn(launch: &Launch) -> io::Result<Child> {
    Command::new(&launch.exe)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .kill_on_drop(true)
        .spawn()
}

async fn join(
    pipes: Pipes,
    pid: u32,
    app: Arc<dyn PluginApp>,
) -> Result<PluginClient<Channel>, StartError> {
    accept(&pipes.app, pid).await?;
    let router = Server::builder().add_service(AppServer::new(AppService(app)));
    link::serve(router, pipes.app).await?;
    accept(&pipes.plugin, pid).await?;
    Ok(PluginClient::new(link::connect(pipes.plugin).await?))
}

async fn accept(pipe: &NamedPipeServer, pid: u32) -> Result<(), StartError> {
    pipe.connect().await?;
    let (client, _) = pipe_client(pipe.as_handle())?;
    if client == pid {
        Ok(())
    } else {
        Err(StartError::Stranger)
    }
}

async fn log_output(id: String, stderr: ChildStderr) {
    let mut reader = BufReader::new(stderr);
    let mut line = Vec::new();
    while let Ok(1..) = reader.read_until(b'\n', &mut line).await {
        let text: String = String::from_utf8_lossy(&line)
            .trim_end()
            .chars()
            .take(LOGGED_CHARS)
            .collect();
        tracing::info!(plugin = %id, text, "plugin.output");
        line.clear();
    }
}

impl Running {
    pub fn pid(&self) -> Option<u32> {
        self.child.id()
    }

    pub async fn call(&self, method: &str, payload_json: String) -> Result<String, PluginError> {
        let request = CallRequest {
            method: method.to_owned(),
            payload_json,
        };
        let answer = self.client.clone().call(request).await;
        let answer = answer.map_err(|status| failure(&status))?;
        Ok(answer.into_inner().payload_json)
    }

    pub async fn stop(self) {
        let Self {
            client,
            mut child,
            _job,
        } = self;
        drop(client);
        if tokio::time::timeout(STOP_TIMEOUT, child.wait())
            .await
            .is_err()
        {
            tracing::warn!("plugin.killed");
        }
    }
}

fn failure(status: &Status) -> PluginError {
    let code = status.code();
    let message = status.message().to_owned();
    if matches!(code, Code::Unavailable | Code::Unknown | Code::Cancelled) {
        PluginError::Gone
    } else if code == Code::Unimplemented {
        PluginError::UnknownMethod
    } else if code == Code::InvalidArgument {
        PluginError::InvalidPayload(message)
    } else {
        PluginError::Failed(message)
    }
}
