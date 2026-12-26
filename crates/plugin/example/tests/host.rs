#![cfg(windows)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mivia_os::{ProcessJob, process_table};
use mivia_plugin_host::{
    AppApi, Manifest, PackageError, PluginError, PluginStore, Request, Response, Running,
    StartError, Status, Trust, async_trait, start,
};
use mivia_plugin_sdk::Capability;
use mivia_plugin_sdk::v1::part::Part as Content;
use mivia_plugin_sdk::v1::target::Target as On;
use mivia_plugin_sdk::v1::{
    Event, EventKind, Folder, GetAppRequest, GetAppResponse, GetResultsRequest, GetResultsResponse,
    GetSeriesRequest, GetSeriesResponse, Image, ImageResult, ListFoldersRequest,
    ListFoldersResponse, NotifyRequest, NotifyResponse, Problem, ProblemKind, SaveImageRequest,
    SaveImageResponse, SendToWindowRequest, SendToWindowResponse, Target, Value, Values, value,
};
use mivia_testkit::update::{TEST_UPDATE_KEY_A, TEST_UPDATE_KEY_B};
use support::{packed, place, store};
use tempfile::TempDir;

mod support;

const EXAMPLE: &str = env!("CARGO_BIN_EXE_mivia-plugin-example");
const MANIFEST: &str = include_str!("../plugin.json");
const FOLDER: &str = r#"{"folderId":"7"}"#;

struct FakeApp {
    outbox: PathBuf,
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
        let from = self.outbox.join(&image.staged_name);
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
            label: Some("Ferrite \"alpha\"".into()),
            unit: "%".to_owned(),
            value: Some(value::Value::Number(69.5)),
            ..Default::default()
        };
        let result = ImageResult {
            parts: vec![
                Content::Values(Values {
                    values: vec![value],
                })
                .into(),
            ],
            ..Default::default()
        };
        Ok(Response::new(GetResultsResponse {
            results: vec![result],
        }))
    }

    async fn send_to_window(
        &self,
        _: Request<SendToWindowRequest>,
    ) -> Result<Response<SendToWindowResponse>, Status> {
        Ok(Response::new(SendToWindowResponse {}))
    }

    async fn notify(&self, _: Request<NotifyRequest>) -> Result<Response<NotifyResponse>, Status> {
        Ok(Response::new(NotifyResponse { shown: true }))
    }
}

fn finished(series: &str) -> Event {
    Event {
        kind: EventKind::SeriesFinished.into(),
        target: Some(on_series(series)),
    }
}

fn on_series(id: &str) -> Target {
    Target {
        target: Some(On::SeriesId(id.to_owned())),
    }
}

fn manifest() -> Manifest {
    let mut manifest: Manifest = serde_json::from_str(MANIFEST).unwrap();
    manifest.capabilities = Capability::ALL
        .iter()
        .map(|capability| capability.as_str().to_owned())
        .collect();
    manifest
}

async fn started(dir: &TempDir) -> Running {
    started_with(dir, manifest()).await
}

async fn started_with(dir: &TempDir, manifest: Manifest) -> Running {
    let place = place(dir.path());
    let folder = dir.path().join("folder");
    std::fs::create_dir_all(&folder).unwrap();
    let app = FakeApp {
        outbox: place.outbox_dir.clone(),
        folder,
    };
    let store = store(dir.path());
    store
        .install(&packed(dir.path(), manifest, EXAMPLE))
        .unwrap();
    let plugin = store.open("example").unwrap();
    start(plugin, &place, Arc::new(app)).await.unwrap()
}

fn other(text: &str) -> PluginError {
    PluginError::Failed(Problem::new(ProblemKind::Other, text))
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
    let mut manifest = manifest();
    manifest.capabilities = vec!["app.read".to_owned(), "folders.read".to_owned()];
    manifest.background.clear();
    manifest.commands.clear();
    manifest.window = None;
    let plugin = started_with(&dir, manifest).await;

    assert!(plugin.call("overview", "null".to_owned()).await.is_ok());
    assert_eq!(
        plugin.call("capture", FOLDER.to_owned()).await,
        Err(other("the plugin did not declare images.save"))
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
        Err(other("unknown folder"))
    );
}

#[tokio::test]
async fn a_stopped_plugin_ends_by_itself() {
    let dir = TempDir::new().unwrap();
    let plugin = started(&dir).await;
    let pid = plugin.pid().unwrap();
    let since = Instant::now();
    let boxes = place(dir.path());
    for folder in [&boxes.inbox_dir, &boxes.outbox_dir] {
        std::fs::write(folder.join("a.png"), "image").unwrap();
    }
    plugin.stop().await;
    assert!(!alive(pid));
    assert!(since.elapsed() < Duration::from_secs(4), "it was killed");

    let again = started(&dir).await;
    assert!(!boxes.inbox_dir.join("a.png").exists());
    assert!(boxes.outbox_dir.join("a.png").exists());
    again.stop().await;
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

async fn stubborn(dir: &TempDir) -> Running {
    let mut manifest = manifest();
    "mivia-plugin-stubborn.exe".clone_into(&mut manifest.exe);
    manifest.files = [(manifest.exe.clone(), String::new())].into();
    manifest.window = None;
    let store = store(dir.path());
    let stubborn = env!("CARGO_BIN_EXE_mivia-plugin-stubborn");
    let package = packed(dir.path(), manifest, stubborn);
    store.install(&package).unwrap();
    let app = Arc::new(FakeApp {
        outbox: dir.path().to_owned(),
        folder: dir.path().to_owned(),
    });
    let plugin = store.open("example").unwrap();
    start(plugin, &place(dir.path()), app).await.unwrap()
}

#[tokio::test]
async fn a_crashed_plugin_has_ended_although_its_helper_lives() {
    let dir = TempDir::new().unwrap();
    let plugin = stubborn(&dir).await;
    let helper = plugin.call("helper", "null".to_owned()).await.unwrap();
    let helper: u32 = helper.parse().unwrap();
    assert!(!plugin.has_ended());

    let pid = plugin.pid().unwrap();
    let killer = ProcessJob::new().unwrap();
    killer.assign(pid).unwrap();
    drop(killer);
    assert!(gone(pid).await);
    assert!(alive(helper));
    assert!(plugin.has_ended());
    assert_eq!(plugin.pid(), None);

    plugin.stop().await;
    assert!(gone(helper).await);
}

#[tokio::test]
async fn a_hanging_call_ends_when_the_plugin_is_killed() {
    for method in ["wait", "block"] {
        let dir = TempDir::new().unwrap();
        let plugin = stubborn(&dir).await;
        let pid = plugin.pid().unwrap();
        let call = plugin.call(method, "null".to_owned());
        let kill = async {
            tokio::time::sleep(Duration::from_millis(200)).await;
            plugin.kill();
        };
        let both = async { tokio::join!(call, kill).0 };
        let answer = tokio::time::timeout(Duration::from_secs(5), both).await;
        assert_eq!(answer.unwrap(), Err(PluginError::Gone));
        assert!(gone(pid).await);
    }
}

#[tokio::test]
async fn a_program_that_is_no_plugin_fails_to_start() {
    let dir = TempDir::new().unwrap();
    let app = Arc::new(FakeApp {
        outbox: dir.path().to_owned(),
        folder: dir.path().to_owned(),
    });
    let store = store(dir.path());
    let whoami = packed(dir.path(), manifest(), r"C:\Windows\System32\whoami.exe");
    store.install(&whoami).unwrap();
    let plugin = store.open("example").unwrap();
    assert!(matches!(
        start(plugin, &place(dir.path()), app).await,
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

#[test]
fn a_plugin_is_installed_listed_and_removed() {
    let dir = TempDir::new().unwrap();
    let store = store(dir.path());
    assert!(store.list().unwrap().is_empty());
    assert_eq!(
        serde_json::from_str::<Manifest>(MANIFEST).unwrap().id,
        "example"
    );

    let mut first = manifest();
    first.version = "1.0.0".to_owned();
    let mut second = manifest();
    second.version = "1.1.0".to_owned();
    let old = packed(dir.path(), first, EXAMPLE);
    let new = packed(dir.path(), second, EXAMPLE);
    store.install(&old).unwrap();
    store.install(&new).unwrap();
    assert!(matches!(
        store.install(&old),
        Err(PackageError::OlderVersion(version)) if version == "1.1.0"
    ));
    let listed = store.list().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].state.as_ref().unwrap().version, "1.1.0");

    store.remove("example").unwrap();
    assert!(store.list().unwrap().is_empty());
    assert!(matches!(
        store.open("example"),
        Err(PackageError::NotInstalled)
    ));
    assert!(matches!(
        store.remove("..\\source"),
        Err(PackageError::NotInstalled)
    ));
}

#[test]
fn a_changed_or_added_file_stops_the_start() {
    let dir = TempDir::new().unwrap();
    let store = store(dir.path());
    store
        .install(&packed(dir.path(), manifest(), EXAMPLE))
        .unwrap();
    let place = dir.path().join("plugins").join("example");

    std::fs::write(place.join("version.dll"), "planted").unwrap();
    assert!(
        matches!(store.open("example"), Err(PackageError::File(name)) if name == "version.dll")
    );
    std::fs::remove_file(place.join("version.dll")).unwrap();

    let plugin = store.open("example").unwrap();
    let exe = place.join("mivia-plugin-example.exe");
    assert!(std::fs::write(&exe, "changed").is_err());
    assert!(std::fs::rename(&exe, place.join("other.exe")).is_err());
    drop(plugin);

    std::fs::write(&exe, "changed").unwrap();
    assert!(matches!(store.open("example"), Err(PackageError::File(_))));
    let text = std::fs::read_to_string(place.join("plugin.json")).unwrap();
    std::fs::write(place.join("plugin.json"), text.replace("Example", "Other")).unwrap();
    assert!(matches!(
        store.open("example"),
        Err(PackageError::Signature)
    ));
}

#[test]
fn a_foreign_key_or_a_broken_file_is_not_installed() {
    let dir = TempDir::new().unwrap();
    let package = packed(dir.path(), manifest(), EXAMPLE);
    let trust = Trust {
        key: TEST_UPDATE_KEY_B.public().unwrap(),
        authenticode: false,
    };
    let foreign = PluginStore::new(dir.path().join("plugins"), trust, Capability::ALL);
    assert!(matches!(
        foreign.install(&package),
        Err(PackageError::Signature)
    ));
    let unsigned = Trust {
        key: TEST_UPDATE_KEY_A.public().unwrap(),
        authenticode: true,
    };
    let strict = PluginStore::new(dir.path().join("plugins"), unsigned, Capability::ALL);
    assert!(matches!(
        strict.install(&package),
        Err(PackageError::Signature)
    ));
    std::fs::write(&package, "no zip").unwrap();
    assert!(matches!(
        store(dir.path()).install(&package),
        Err(PackageError::NoPackage)
    ));
    assert!(store(dir.path()).list().unwrap().is_empty());
}

#[test]
fn an_interrupted_update_keeps_the_old_version() {
    let dir = TempDir::new().unwrap();
    let store = store(dir.path());
    store
        .install(&packed(dir.path(), manifest(), EXAMPLE))
        .unwrap();
    let root = dir.path().join("plugins");
    std::fs::rename(root.join("example"), root.join(".outgoing-example")).unwrap();

    assert_eq!(store.list().unwrap().len(), 1);
    let of_another = root.join(".outgoing-camera");
    std::fs::create_dir(&of_another).unwrap();
    store.open("example").unwrap();
    assert!(of_another.exists());
}

#[test]
fn a_plugin_in_the_folder_of_another_one_does_not_start() {
    let dir = TempDir::new().unwrap();
    let store = store(dir.path());
    store
        .install(&packed(dir.path(), manifest(), EXAMPLE))
        .unwrap();
    let root = dir.path().join("plugins");
    std::fs::rename(root.join("example"), root.join("camera")).unwrap();

    let other = |id: &str| id == "example";
    assert!(matches!(store.open("camera"), Err(PackageError::OtherPlugin(id)) if other(&id)));
    let listed = store.list().unwrap().remove(0).state;
    assert!(matches!(listed, Err(PackageError::OtherPlugin(id)) if other(&id)));
    store.remove("camera").unwrap();
}

#[tokio::test]
async fn a_stopped_plugin_can_be_replaced_at_once() {
    let dir = TempDir::new().unwrap();
    let plugin = started(&dir).await;
    let store = store(dir.path());
    let package = packed(dir.path(), manifest(), EXAMPLE);
    assert!(store.install(&package).is_err());
    store.open("example").unwrap();
    let page = store.read_file("example", "ui/index.html").unwrap();
    assert!(page.starts_with(b"<!doctype html>"));
    assert!(store.read_file("example", "ui/other.html").is_err());
    plugin.stop().await;
    store.install(&package).unwrap();
    store.remove("example").unwrap();
}
