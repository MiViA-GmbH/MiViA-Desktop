#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use mivia_os::{ProcessJob, process_table};
use mivia_plugin_host::{Launch, Running, StartError, start};
use mivia_ports::plugin::{PluginApp, PluginError, PluginFolder, SaveImage};
use tempfile::TempDir;

const EXAMPLE: &str = env!("CARGO_BIN_EXE_mivia-plugin-example");

struct FakeApp {
    staging: PathBuf,
    folder: PathBuf,
}

#[async_trait]
impl PluginApp for FakeApp {
    async fn folders(&self) -> Result<Vec<PluginFolder>, String> {
        Ok(vec![PluginFolder {
            id: "7".to_owned(),
            name: "Samples".to_owned(),
        }])
    }

    async fn save_image(&self, image: SaveImage) -> Result<String, String> {
        if image.folder_id != "7" {
            return Err("unknown folder".to_owned());
        }
        let from = self.staging.join(&image.staged_name);
        std::fs::rename(from, self.folder.join(&image.file_name)).map_err(|e| e.to_string())?;
        Ok(image.file_name)
    }
}

fn launch(dir: &Path, exe: &str) -> Launch {
    Launch {
        id: "example".to_owned(),
        exe: PathBuf::from(exe),
        data_dir: dir.join("data"),
        staging_dir: dir.join("staging"),
        language: "en".to_owned(),
    }
}

async fn started(dir: &TempDir) -> Running {
    let launch = launch(dir.path(), EXAMPLE);
    std::fs::create_dir_all(&launch.staging_dir).unwrap();
    let folder = dir.path().join("folder");
    std::fs::create_dir_all(&folder).unwrap();
    let app = FakeApp {
        staging: launch.staging_dir.clone(),
        folder,
    };
    start(&launch, Arc::new(app)).await.unwrap()
}

fn alive(pid: u32) -> bool {
    process_table().unwrap().iter().any(|row| row.pid == pid)
}

async fn gone(pid: u32) -> bool {
    let since = Instant::now();
    while alive(pid) {
        if since.elapsed() > Duration::from_secs(5) {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    true
}

#[tokio::test]
async fn a_capture_goes_from_the_plugin_to_the_folder() {
    let dir = TempDir::new().unwrap();
    let plugin = started(&dir).await;

    let folders = plugin.call("folders", "null".to_owned()).await.unwrap();
    assert_eq!(folders, r#"[{"id":"7","name":"Samples"}]"#);

    let payload = r#"{"folderId":"7"}"#.to_owned();
    let saved = plugin.call("capture", payload).await.unwrap();
    assert_eq!(saved, r#"{"fileName":"example-1.png"}"#);
    let image = std::fs::read(dir.path().join("folder").join("example-1.png")).unwrap();
    assert!(image.starts_with(b"\x89PNG"));

    plugin.stop().await;
}

#[tokio::test]
async fn errors_keep_their_meaning_across_the_process_border() {
    let dir = TempDir::new().unwrap();
    let plugin = started(&dir).await;
    let call = async |method, payload: &str| plugin.call(method, payload.to_owned()).await;

    assert_eq!(call("nope", "null").await, Err(PluginError::UnknownMethod));
    assert_eq!(
        call("capture", "{}").await,
        Err(PluginError::InvalidPayload(
            "folderId is missing".to_owned()
        ))
    );
    assert!(matches!(
        call("capture", "not json").await,
        Err(PluginError::InvalidPayload(_))
    ));
    assert_eq!(
        call("capture", r#"{"folderId":"8"}"#).await,
        Err(PluginError::Failed("unknown folder".to_owned()))
    );
}

#[tokio::test]
async fn a_stopped_plugin_ends_by_itself() {
    let dir = TempDir::new().unwrap();
    let plugin = started(&dir).await;
    let pid = plugin.pid().unwrap();
    let since = Instant::now();
    plugin.stop().await;
    assert!(!alive(pid));
    assert!(since.elapsed() < Duration::from_secs(4), "it was killed");
}

#[tokio::test]
async fn dropping_the_handle_ends_the_process() {
    let dir = TempDir::new().unwrap();
    let plugin = started(&dir).await;
    let pid = plugin.pid().unwrap();
    assert!(alive(pid));
    drop(plugin);
    assert!(gone(pid).await);
}

#[tokio::test]
async fn a_killed_plugin_is_reported_as_gone() {
    let dir = TempDir::new().unwrap();
    let plugin = started(&dir).await;
    let killer = ProcessJob::new().unwrap();
    killer.assign(plugin.pid().unwrap()).unwrap();
    drop(killer);
    let since = Instant::now();
    let answer = plugin.call("folders", "null".to_owned()).await;
    assert_eq!(answer, Err(PluginError::Gone));
    assert!(since.elapsed() < Duration::from_secs(1));
}

#[tokio::test]
async fn a_program_that_is_no_plugin_fails_to_start() {
    let dir = TempDir::new().unwrap();
    let app = Arc::new(FakeApp {
        staging: dir.path().to_owned(),
        folder: dir.path().to_owned(),
    });
    let whoami = launch(dir.path(), r"C:\Windows\System32\whoami.exe");
    assert!(matches!(
        start(&whoami, app).await,
        Err(StartError::Ended | StartError::Io(_))
    ));
}

#[test]
fn the_plugin_refuses_to_run_on_its_own() {
    let output = std::process::Command::new(EXAMPLE)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(!output.status.success());
}
