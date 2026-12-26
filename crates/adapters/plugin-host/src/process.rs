use std::io;
use std::os::windows::io::AsHandle;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use mivia_os::{ProcessJob, create_async_pipe, current_user_sid, pipe_client};
use mivia_plugin_sdk::v1::app_server::{App, AppServer};
use mivia_plugin_sdk::v1::plugin_client::PluginClient;
use mivia_plugin_sdk::v1::{CallRequest, Event, Problem, RunCommandRequest, Target, Text};
use mivia_plugin_sdk::{Capability, SDK_VERSION, Start, link, problem_of};
use parking_lot::Mutex;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::NamedPipeServer;
use tokio::process::{Child, ChildStderr, Command};
use tonic::transport::{Channel, Server};
use tonic::{Code, Status};

use crate::guard::Guard;
use crate::manifest::Manifest;
use crate::store::Verified;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const START_TIMEOUT: Duration = Duration::from_secs(15);
const STOP_TIMEOUT: Duration = Duration::from_secs(5);
const EXIT_CHECK: Duration = Duration::from_millis(10);
const LOGGED_BYTES: u64 = 2000;

#[derive(Clone, Debug)]
pub struct Place {
    pub data_dir: PathBuf,
    pub inbox_dir: PathBuf,
    pub outbox_dir: PathBuf,
    pub language: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PluginError {
    Gone,
    NotDeclared,
    UnknownMethod,
    InvalidPayload(String),
    Incomplete(String),
    Failed(Problem),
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
    pub(crate) client: PluginClient<Channel>,
    pub(crate) outbox_dir: PathBuf,
    capabilities: Vec<Capability>,
    child: Mutex<Child>,
    job: ProcessJob,
    plugin: Verified,
}

struct Pipes {
    plugin: NamedPipeServer,
    app: NamedPipeServer,
}

pub async fn start<A: App>(
    plugin: Verified,
    place: &Place,
    app: Arc<A>,
) -> Result<Running, StartError> {
    let capabilities = plugin.manifest.capabilities();
    let (pipes, line) = prepare(place)?;
    let guard = Guard::new(
        AppServer::from_arc(app).max_decoding_message_size(link::MAX_MESSAGE_BYTES),
        capabilities.clone(),
    );
    let mut child = spawn(&plugin.dir.join(&plugin.manifest.exe), &place.data_dir)?;
    let pid = child.id().ok_or(StartError::Ended)?;
    let job = ProcessJob::new()?;
    job.assign(pid)?;
    if let Some(stderr) = child.stderr.take() {
        tokio::spawn(log_output(plugin.manifest.id.clone(), stderr));
    }
    let mut stdin = child.stdin.take().ok_or(StartError::Ended)?;
    stdin.write_all(&line).await?;
    drop(stdin);
    let client = tokio::select! {
        linked = tokio::time::timeout(START_TIMEOUT, join(pipes, pid, guard)) => {
            linked.map_err(|_| StartError::Timeout)??
        }
        _ = child.wait() => return Err(StartError::Ended),
    };
    Ok(Running {
        client,
        outbox_dir: place.outbox_dir.clone(),
        capabilities,
        child: Mutex::new(child),
        job,
        plugin,
    })
}

fn make_folders(place: &Place) -> io::Result<()> {
    match std::fs::remove_dir_all(&place.inbox_dir) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        Ok(()) | Err(_) => {}
    }
    for folder in [&place.inbox_dir, &place.outbox_dir, &place.data_dir] {
        std::fs::create_dir_all(folder)?;
    }
    Ok(())
}

fn prepare(place: &Place) -> Result<(Pipes, Vec<u8>), StartError> {
    make_folders(place)?;
    let sid = current_user_sid()?;
    let plugin_pipe = pipe_name()?;
    let app_pipe = pipe_name()?;
    let pipes = Pipes {
        plugin: create_async_pipe(&plugin_pipe, &sid)?,
        app: create_async_pipe(&app_pipe, &sid)?,
    };
    let start = Start {
        sdk: SDK_VERSION,
        plugin_pipe,
        app_pipe,
        data_dir: place.data_dir.clone(),
        inbox_dir: place.inbox_dir.clone(),
        outbox_dir: place.outbox_dir.clone(),
        language: place.language.clone(),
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

fn spawn(exe: &Path, folder: &Path) -> io::Result<Child> {
    Command::new(exe)
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .kill_on_drop(true)
        .spawn()
}

async fn join<A: App>(
    pipes: Pipes,
    pid: u32,
    app: Guard<AppServer<A>>,
) -> Result<PluginClient<Channel>, StartError> {
    accept(&pipes.app, pid).await?;
    let router = Server::builder().add_service(app);
    link::serve(router, pipes.app).await?;
    accept(&pipes.plugin, pid).await?;
    let client = PluginClient::new(link::connect(pipes.plugin).await?);
    Ok(client.max_decoding_message_size(link::MAX_MESSAGE_BYTES))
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
    let mut inside = false;
    while let Ok(1..) = (&mut reader)
        .take(LOGGED_BYTES)
        .read_until(b'\n', &mut line)
        .await
    {
        if !inside {
            let text = String::from_utf8_lossy(&line);
            tracing::info!(plugin = %id, text = text.trim_end(), "plugin.output");
        }
        inside = !line.ends_with(b"\n");
        line.clear();
    }
}

impl Running {
    pub fn has_ended(&self) -> bool {
        let is_alive = matches!(self.child.lock().try_wait(), Ok(None));
        !is_alive || !self.job.is_running()
    }

    pub fn manifest(&self) -> &Manifest {
        &self.plugin.manifest
    }

    pub fn pid(&self) -> Option<u32> {
        self.child.lock().id()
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

    pub async fn send_event(&self, event: Event) -> Result<(), PluginError> {
        self.require(Capability::for_event(event.kind()))?;
        let answer = self.client.clone().handle_event(event).await;
        answer.map(drop).map_err(|status| failure(&status))
    }

    pub async fn run_command(&self, command: &str, target: Target) -> Result<Text, PluginError> {
        self.require(Some(Capability::UiCommand))?;
        let request = RunCommandRequest {
            command: command.to_owned(),
            target: Some(target),
        };
        let answer = self.client.clone().run_command(request).await;
        let answer = answer.map_err(|status| failure(&status))?;
        Ok(answer.into_inner().text.unwrap_or_default())
    }

    pub(crate) fn require(&self, needed: Option<Capability>) -> Result<(), PluginError> {
        match needed {
            Some(needed) if self.capabilities.contains(&needed) => Ok(()),
            _ => Err(PluginError::NotDeclared),
        }
    }

    pub fn kill(&self) {
        if let Err(error) = self.job.terminate() {
            tracing::warn!(%error, "plugin.killFailed");
        }
    }

    pub async fn stop(self) {
        let Self {
            client,
            child,
            job,
            plugin: _plugin,
            ..
        } = self;
        drop(client);
        let mut child = child.into_inner();
        let ended = tokio::time::timeout(STOP_TIMEOUT, child.wait()).await;
        if ended.is_err() {
            tracing::warn!("plugin.killed");
        }
        if let Err(error) = job.terminate() {
            tracing::warn!(%error, "plugin.killFailed");
        }
        let gone = async {
            while job.is_running() {
                tokio::time::sleep(EXIT_CHECK).await;
            }
        };
        if tokio::time::timeout(STOP_TIMEOUT, gone).await.is_err() {
            tracing::warn!("plugin.stillRunning");
        }
    }
}

pub(crate) fn failure(status: &Status) -> PluginError {
    let code = status.code();
    let message = status.message().to_owned();
    if link::is_lost(status) {
        PluginError::Gone
    } else if code == Code::Unimplemented {
        PluginError::UnknownMethod
    } else if code == Code::InvalidArgument {
        PluginError::InvalidPayload(message)
    } else {
        PluginError::Failed(problem_of(status))
    }
}
