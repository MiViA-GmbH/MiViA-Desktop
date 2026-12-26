#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use mivia_plugin_host::{
    AppApi, Manifest, ManifestError, PackageError, PluginError, PluginStore, Request, Response,
    Running, Status, Trust, async_trait, start,
};
use mivia_plugin_sdk::Capability;
use mivia_plugin_sdk::v1::part::Part as Content;
use mivia_plugin_sdk::v1::{
    AddSourceImageRequest, AddSourceImageResponse, BuildReportRequest, CheckImageRequest,
    CheckSettingsRequest, ConvertImageRequest, DescribeImageRequest, EndJobRequest,
    ExportSeriesRequest, ExtendResultRequest, FinishSourceSeriesRequest,
    FinishSourceSeriesResponse, GetComputeStateRequest, GetDetailsRequest, GetJobResultRequest,
    GetJobsRequest, GetResultsRequest, GetResultsResponse, GetSecretRequest, GetSecretResponse,
    GetSeriesRequest, GetSeriesResponse, GetSettingsRequest, GetSettingsResponse, Image, JobState,
    ListComputeModelsRequest, ModelChoice, ProblemKind, Result as Computed, SaveSettingsRequest,
    SaveSettingsResponse, Secret, SetStatusRequest, SetStatusResponse, Setting, StagedImage,
    StartJobRequest, StartSourceRequest, StopSourceRequest, Value, Values, Verdict,
};
use mivia_testkit::update::TEST_UPDATE_KEY_A;
use parking_lot::Mutex;
use support::{packed, place, store};
use tempfile::TempDir;
use tokio::sync::Notify;

mod support;

const MICROSCOPE: (&str, &str) = (
    include_str!("../src/microscope/plugin.json"),
    env!("CARGO_BIN_EXE_mivia-plugin-microscope"),
);
const COMPUTE: (&str, &str) = (
    include_str!("../src/compute/plugin.json"),
    env!("CARGO_BIN_EXE_mivia-plugin-compute"),
);
const TOOLS: (&str, &str) = (
    include_str!("../src/tools/plugin.json"),
    env!("CARGO_BIN_EXE_mivia-plugin-tools"),
);
const SOON: Duration = Duration::from_secs(10);

struct FakeApp {
    staging: PathBuf,
    folder: PathBuf,
    settings: Mutex<Vec<Setting>>,
    secrets: Mutex<Vec<Secret>>,
    statuses: Mutex<Vec<SetStatusRequest>>,
    finished: Notify,
}

#[async_trait]
impl AppApi for FakeApp {
    async fn get_settings(
        &self,
        _: Request<GetSettingsRequest>,
    ) -> Result<Response<GetSettingsResponse>, Status> {
        Ok(Response::new(GetSettingsResponse {
            settings: self.settings.lock().clone(),
            version: 1,
        }))
    }

    async fn get_secret(
        &self,
        request: Request<GetSecretRequest>,
    ) -> Result<Response<GetSecretResponse>, Status> {
        let name = request.into_inner().name;
        let secrets = self.secrets.lock();
        let secret = secrets.iter().find(|secret| secret.name == name).cloned();
        Ok(Response::new(GetSecretResponse { secret }))
    }

    async fn save_settings(
        &self,
        request: Request<SaveSettingsRequest>,
    ) -> Result<Response<SaveSettingsResponse>, Status> {
        let mut settings = self.settings.lock();
        for setting in request.into_inner().settings {
            settings.retain(|present| present.name != setting.name);
            settings.push(setting);
        }
        Ok(Response::new(SaveSettingsResponse {}))
    }

    async fn set_status(
        &self,
        request: Request<SetStatusRequest>,
    ) -> Result<Response<SetStatusResponse>, Status> {
        self.statuses.lock().push(request.into_inner());
        Ok(Response::new(SetStatusResponse {}))
    }

    async fn add_source_image(
        &self,
        request: Request<AddSourceImageRequest>,
    ) -> Result<Response<AddSourceImageResponse>, Status> {
        let image = request.into_inner();
        let from = self.staging.join(&image.staged_name);
        std::fs::rename(from, self.folder.join(&image.file_name))?;
        Ok(Response::new(AddSourceImageResponse {
            file_name: image.file_name,
        }))
    }

    async fn finish_source_series(
        &self,
        _: Request<FinishSourceSeriesRequest>,
    ) -> Result<Response<FinishSourceSeriesResponse>, Status> {
        self.finished.notify_one();
        Ok(Response::new(FinishSourceSeriesResponse {}))
    }

    async fn get_series(
        &self,
        _: Request<GetSeriesRequest>,
    ) -> Result<Response<GetSeriesResponse>, Status> {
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
        Ok(Response::new(GetResultsResponse {
            results: vec![one_value()],
        }))
    }
}

fn one_value() -> Computed {
    let values = vec![Value::default()];
    Computed {
        parts: vec![Content::Values(Values { values }).into()],
        ..Default::default()
    }
}

fn read(manifest: &str) -> Manifest {
    serde_json::from_str(manifest).unwrap()
}

fn secret(name: &str) -> Secret {
    Secret {
        name: name.to_owned(),
        text: "hunter2".to_owned(),
    }
}

struct Ready {
    plugin: Running,
    app: Arc<FakeApp>,
}

async fn started(dir: &Path, manifest: Manifest, exe: &str, secrets: Vec<Secret>) -> Ready {
    let place = place(dir);
    let folder = dir.join("folder");
    for folder in [&place.staging_dir, &place.data_dir, &folder] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let app = Arc::new(FakeApp {
        staging: place.staging_dir.clone(),
        folder,
        settings: Mutex::new(vec![Setting::text("address", "10.0.0.7")]),
        secrets: Mutex::new(secrets),
        statuses: Mutex::default(),
        finished: Notify::new(),
    });
    let store = store(dir);
    let id = manifest.id.clone();
    store.install(&packed(dir, manifest, exe)).unwrap();
    let plugin = store.open(&id).unwrap();
    let plugin = start(plugin, &place, Arc::clone(&app)).await.unwrap();
    Ready { plugin, app }
}

async fn compute(dir: &Path) -> Ready {
    started(dir, read(COMPUTE.0), COMPUTE.1, vec![secret("license")]).await
}

fn source(images: f64) -> StartSourceRequest {
    StartSourceRequest {
        provider: "camera".to_owned(),
        source_id: "7".to_owned(),
        options: vec![Setting::number("images", images)],
    }
}

fn job(job_id: &str, staged_name: &str) -> StartJobRequest {
    StartJobRequest {
        provider: "local".to_owned(),
        job_id: job_id.to_owned(),
        image: Some(staged(staged_name)),
        model: Some(ModelChoice {
            model_id: "brightness".to_owned(),
            customization_id: None,
        }),
        data: None,
    }
}

fn staged(name: &str) -> StagedImage {
    StagedImage {
        staged_name: name.to_owned(),
        file_name: name.to_owned(),
    }
}

async fn state(plugin: &Running, job_id: &str) -> JobState {
    let request = GetJobsRequest {
        provider: "local".to_owned(),
        job_ids: vec![job_id.to_owned()],
    };
    plugin.get_jobs(request).await.unwrap().jobs[0].state()
}

fn result_of(job_id: &str) -> GetJobResultRequest {
    GetJobResultRequest {
        provider: "local".to_owned(),
        job_id: job_id.to_owned(),
    }
}

fn end_of(job_id: &str) -> EndJobRequest {
    EndJobRequest {
        provider: "local".to_owned(),
        job_id: job_id.to_owned(),
    }
}

#[tokio::test]
async fn any_microscope_works_with_the_same_local_computing() {
    let computing = TempDir::new().unwrap();
    let local = compute(computing.path()).await;
    let info = GetComputeStateRequest {
        provider: "local".to_owned(),
    };
    let info = local.plugin.get_compute_state(info).await.unwrap();
    assert_eq!(info.problem, None);

    for id in ["microscope", "other-microscope"] {
        let dir = TempDir::new().unwrap();
        let mut manifest = read(MICROSCOPE.0);
        manifest.id = id.to_owned();
        let password = vec![secret("password")];
        let camera = started(dir.path(), manifest, MICROSCOPE.1, password).await;
        camera.plugin.start_source(source(2.0)).await.unwrap();
        let finished = tokio::time::timeout(SOON, camera.app.finished.notified());
        finished.await.unwrap();
        assert_eq!(camera.app.statuses.lock()[0].text, "Connected to 10.0.0.7");
        let position = Setting::number("position", 2.0);
        assert!(camera.app.settings.lock().contains(&position));

        for name in ["field-1.png", "field-2.png"] {
            let image = std::fs::read(camera.app.folder.join(name)).unwrap();
            std::fs::write(local.app.staging.join(name), &image).unwrap();
            let job_id = format!("{id}-{}", name.trim_end_matches(".png"));
            local.plugin.start_job(job(&job_id, name)).await.unwrap();
            assert_eq!(state(&local.plugin, &job_id).await, JobState::Done);
            let answer = local.plugin.get_job_result(result_of(&job_id)).await;
            let answer = answer.unwrap();
            let result = answer.result.unwrap();
            assert_eq!(result.parts.len(), 3);
            assert_eq!(result.values().count(), 1);
            let picture = local.app.staging.join(&answer.files[0].staged_name);
            assert_eq!(std::fs::read(picture).unwrap(), image);
        }
        camera.plugin.stop().await;
    }
}

#[tokio::test]
async fn a_job_is_computed_once_and_kept_until_it_is_ended() {
    let dir = TempDir::new().unwrap();
    let first = compute(dir.path()).await;
    std::fs::write(first.app.staging.join("a.png"), "image").unwrap();
    first.plugin.start_job(job("1", "a.png")).await.unwrap();
    first.plugin.stop().await;

    let second = compute(dir.path()).await;
    second.plugin.start_job(job("1", "a.png")).await.unwrap();
    let log = dir.path().join("data").join("jobs").join("computed.txt");
    assert_eq!(std::fs::read_to_string(log).unwrap(), "1\n");
    let result = second.plugin.get_job_result(result_of("1")).await;
    assert!(result.is_ok());
    for _ in 0..2 {
        second.plugin.end_job(end_of("1")).await.unwrap();
    }
    assert_eq!(state(&second.plugin, "1").await, JobState::Unknown);
}

#[tokio::test]
async fn computing_without_a_license_says_what_is_missing() {
    let dir = TempDir::new().unwrap();
    let local = started(dir.path(), read(COMPUTE.0), COMPUTE.1, Vec::new()).await;
    let provider = "local".to_owned();
    let info = local.plugin.get_compute_state(GetComputeStateRequest {
        provider: provider.clone(),
    });
    let problem = info.await.unwrap().problem.unwrap();
    assert_eq!(problem.kind(), ProblemKind::License);
    let models = ListComputeModelsRequest { provider };
    let models = local.plugin.list_compute_models(models).await.unwrap();
    assert_eq!(models.models[0].version, "1.0.0");
    assert_eq!(
        local.plugin.start_job(job("1", "a.png")).await,
        Err(PluginError::Failed("Enter the license key.".to_owned()))
    );
}

#[tokio::test]
async fn settings_are_checked_and_a_missing_password_is_shown() {
    let dir = TempDir::new().unwrap();
    let camera = started(dir.path(), read(MICROSCOPE.0), MICROSCOPE.1, Vec::new()).await;
    let check = async |settings| {
        let request = CheckSettingsRequest {
            settings,
            secrets: vec![secret("password")],
        };
        camera.plugin.check_settings(request).await.unwrap()
    };
    assert_eq!(check(Vec::new()).await.problems[0].field, "address");
    let answer = check(vec![Setting::text("address", "10.0.0.7")]).await;
    assert_eq!(answer.text, "The microscope answers.");

    assert!(camera.plugin.start_source(source(1.0)).await.is_err());
    let shown = camera.app.statuses.lock()[0].problem.clone().unwrap();
    assert_eq!(shown.kind(), ProblemKind::SignIn);
}

#[tokio::test]
async fn a_stopped_source_takes_no_more_images() {
    let dir = TempDir::new().unwrap();
    let password = vec![secret("password")];
    let camera = started(dir.path(), read(MICROSCOPE.0), MICROSCOPE.1, password).await;
    camera.plugin.start_source(source(10_000.0)).await.unwrap();
    let stop = StopSourceRequest {
        provider: "camera".to_owned(),
        source_id: "7".to_owned(),
    };
    camera.plugin.stop_source(stop).await.unwrap();
    let count = || std::fs::read_dir(&camera.app.folder).unwrap().count();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let before = count();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(count(), before);
}

#[tokio::test]
async fn images_and_results_pass_through_the_other_points() {
    let dir = TempDir::new().unwrap();
    let tools = started(dir.path(), read(TOOLS.0), TOOLS.1, Vec::new()).await;
    let plugin = &tools.plugin;
    std::fs::write(tools.app.staging.join("a.raw"), "raw").unwrap();

    let converted = plugin.convert_image(ConvertImageRequest {
        provider: "raw".to_owned(),
        file: Some(staged("a.raw")),
    });
    let converted = converted.await.unwrap().images.remove(0);
    let image = converted.image.unwrap();
    assert_eq!(image.file_name, "a.raw.png");

    let checked = plugin.check_image(CheckImageRequest {
        provider: "size".to_owned(),
        image: Some(staged("a.raw")),
        options: Vec::new(),
    });
    assert_eq!(checked.await.unwrap().verdict(), Verdict::Warn);

    let described = plugin.describe_image(DescribeImageRequest {
        provider: "scale".to_owned(),
        image: Some(image),
        options: Vec::new(),
    });
    assert_eq!(described.await.unwrap().data, converted.data);

    let extended = plugin.extend_result(ExtendResultRequest {
        provider: "grade".to_owned(),
        result: Some(one_value()),
        options: Vec::new(),
    });
    assert_eq!(extended.await.unwrap().parts.len(), 1);

    let exported = plugin.export_series(ExportSeriesRequest {
        provider: "orders".to_owned(),
        series_id: "3".to_owned(),
        options: Vec::new(),
    });
    assert_eq!(exported.await.unwrap().text, "Sent as order 3");

    let details = plugin.get_details(GetDetailsRequest {
        provider: "order".to_owned(),
        target: None,
    });
    assert_eq!(details.await.unwrap().details[0].value, "A-17");
}

#[tokio::test]
async fn a_plugin_builds_a_report_from_app_data() {
    let dir = TempDir::new().unwrap();
    let local = compute(dir.path()).await;
    let request = |provider: &str| BuildReportRequest {
        provider: provider.to_owned(),
        series_ids: vec!["3".to_owned()],
        name: "Week 52".to_owned(),
        options: Vec::new(),
    };
    let report = local.plugin.build_report(request("text")).await.unwrap();
    let report = std::fs::read_to_string(local.app.staging.join(report.staged_name));
    assert_eq!(report.unwrap(), "Week 52\nsteel.png: 1\n");
    assert_eq!(
        local.plugin.build_report(request("local")).await,
        Err(PluginError::NotDeclared)
    );
}

#[test]
fn an_app_without_a_point_asks_for_a_newer_app() {
    let dir = TempDir::new().unwrap();
    let package = packed(dir.path(), read(MICROSCOPE.0), MICROSCOPE.1);
    let trust = Trust {
        key: TEST_UPDATE_KEY_A.public().unwrap(),
        authenticode: false,
    };
    let known = &[Capability::SettingsOwn, Capability::StatusShow];
    let older = PluginStore::new(dir.path().join("plugins"), trust, known);
    let asks = |error: PackageError| {
        let PackageError::Manifest(ManifestError::NewerApp(name)) = error else {
            return false;
        };
        name == "source.provide"
    };
    assert!(older.inspect(&package).is_err_and(asks));
    assert!(older.install(&package).is_err_and(asks));
}
