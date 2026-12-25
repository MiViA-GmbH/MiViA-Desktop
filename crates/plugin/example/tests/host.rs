#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mivia_os::{ProcessJob, process_table};
use mivia_plugin_host::{
    AppApi, Launch, PluginError, Request, Response, Running, StartError, Status, async_trait, start,
};
use mivia_plugin_sdk::Capability;
use mivia_plugin_sdk::v1::target::Target as On;
use mivia_plugin_sdk::v1::{
    Event, EventKind, Folder, GetAppRequest, GetAppResponse, GetResultsRequest, GetResultsResponse,
    GetSeriesRequest, GetSeriesResponse, Image, ListFoldersRequest, ListFoldersResponse,
    NotifyRequest, NotifyResponse, SaveImageRequest, SaveImageResponse, Target, Value, value,
};
use tempfile::TempDir;

const EXAMPLE: &str = env!("CARGO_BIN_EXE_mivia-plugin-example");
const FOLDER: &str = r#"{"folderId":"7"}"#;

struct FakeApp {
    staging: PathBuf,
    folder: PathBuf,
}

#[async_trait]
impl AppApi for FakeApp {
    async fn get_app(&self, _: Request<GetAppRequest>) -> Result<Response<GetAppResponse>, Status> {
        Ok(Response::new(GetAppResponse {
            version: "2.1.0".to_owned(),
            ..Default::default()
        }))
    }

    async fn list_folders(
        &self,
        _: Request<ListFoldersRequest>,
    ) -> Result<Response<ListFoldersResponse>, Status> {
        let folder = Folder {
            id: "7".to_owned(),
            name: "Samples".to_owned(),
            ..Default::default()
        };
        Ok(Response::new(ListFoldersResponse {
            folders: vec![folder],
        }))
    }

    async fn save_image(
        &self,
        request: Request<SaveImageRequest>,
    ) -> Result<Response<SaveImageResponse>, Status> {
        let image = request.into_inner();
        if image.folder_id != "7" {
            return Err(Status::failed_precondition("unknown folder"));
        }
        let from = self.staging.join(&image.staged_name);
        std::fs::rename(from, self.folder.join(&image.file_name))?;
        Ok(Response::new(SaveImageResponse {
            file_name: image.file_name,
        }))
    }

    async fn get_series(
        &self,
        request: Request<GetSeriesRequest>,
    ) -> Result<Response<GetSeriesResponse>, Status> {
        assert_eq!(request.into_inner().series_id, "3");
        let image = Image {
            id: "31".to_owned(),
            file_name: "steel.png".to_owned(),
            ..Default::default()
        };
        Ok(Response::new(GetSeriesResponse {
            images: vec![image],
            ..Default::default()
        }))
    }

    async fn get_results(
        &self,
        _: Request<GetResultsRequest>,
    ) -> Result<Response<GetResultsResponse>, Status> {
        let value = Value {
            label: "Ferrite \"alpha\"".to_owned(),
            unit: "%".to_owned(),
            value: Some(value::Value::Number(69.5)),
            ..Default::default()
        };
        let result = mivia_plugin_sdk::v1::Result {
            values: vec![value],
            ..Default::default()
        };
        Ok(Response::new(GetResultsResponse {
            results: vec![result],
        }))
    }

    async fn notify(&self, _: Request<NotifyRequest>) -> Result<Response<NotifyResponse>, Status> {
        Ok(Response::new(NotifyResponse {}))
    }
}

fn finished(series: &str) -> Event {
    Event {
        id: 1,
        kind: EventKind::SeriesFinished.into(),
        target: Some(on_series(series)),
    }
}

fn on_series(id: &str) -> Target {
    Target {
        target: Some(On::SeriesId(id.to_owned())),
    }
}

fn launch(dir: &Path, exe: &str) -> Launch {
    Launch {
        id: "example".to_owned(),
        exe: PathBuf::from(exe),
        data_dir: dir.join("data"),
        staging_dir: dir.join("staging"),
        language: "en".to_owned(),
        capabilities: Capability::ALL.to_vec(),
    }
}

async fn started(dir: &TempDir) -> Running {
    started_with(dir, Capability::ALL).await
}

async fn started_with(dir: &TempDir, capabilities: &[Capability]) -> Running {
    let mut launch = launch(dir.path(), EXAMPLE);
    launch.capabilities = capabilities.to_vec();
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

    let saved = plugin.call("capture", FOLDER.to_owned()).await.unwrap();
    assert_eq!(saved, r#"{"fileName":"example-1.png"}"#);
    let image = std::fs::read(dir.path().join("folder").join("example-1.png")).unwrap();
    assert!(image.starts_with(b"\x89PNG"));

    plugin.stop().await;
}

#[tokio::test]
async fn the_plugin_reads_app_data() {
    let dir = TempDir::new().unwrap();
    let plugin = started(&dir).await;
    let overview = plugin.call("overview", "null".to_owned()).await.unwrap();
    assert_eq!(
        overview,
        r#"{"appVersion":"2.1.0","folders":[{"id":"7","name":"Samples"}]}"#
    );
}

#[tokio::test]
async fn a_finished_series_and_a_menu_command_export_the_results() {
    let dir = TempDir::new().unwrap();
    let plugin = started(&dir).await;
    let file = dir.path().join("data").join("last-export.csv");
    let expected =
        "image;value;unit;result\n\"steel.png\";\"Ferrite \"\"alpha\"\"\";\"%\";\"69.5\"\n";

    plugin.send_event(finished("3")).await.unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), expected);

    std::fs::remove_file(&file).unwrap();
    plugin.run_command("export", on_series("3")).await.unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), expected);

    let unknown = plugin.run_command("other", on_series("3")).await;
    assert_eq!(unknown, Err(PluginError::UnknownMethod));
}

#[tokio::test]
async fn only_declared_capabilities_work() {
    let dir = TempDir::new().unwrap();
    let plugin = started_with(&dir, &[Capability::AppRead, Capability::FoldersRead]).await;

    assert!(plugin.call("overview", "null".to_owned()).await.is_ok());
    assert_eq!(
        plugin.call("capture", FOLDER.to_owned()).await,
        Err(PluginError::Failed(
            "the plugin did not declare images.save".to_owned()
        ))
    );
    assert!(!dir.path().join("folder").join("example-1.png").exists());
    assert_eq!(
        plugin.send_event(finished("3")).await,
        Err(PluginError::NotDeclared)
    );
    assert_eq!(
        plugin.run_command("export", on_series("3")).await,
        Err(PluginError::NotDeclared)
    );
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
    let answer = plugin.call("overview", "null".to_owned()).await;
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
