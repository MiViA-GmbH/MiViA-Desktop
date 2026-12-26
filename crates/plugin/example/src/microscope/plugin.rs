use std::collections::HashMap;
use std::future::{Future, ready};
use std::time::Duration;

use mivia_plugin_sdk::v1::setting::Value;
use mivia_plugin_sdk::v1::{
    AddSourceImageRequest, CheckSettingsRequest, CheckSettingsResponse, FieldProblem,
    FinishSourceSeriesRequest, ImageData, Problem, ProblemKind, SaveSettingsRequest,
    SetStatusRequest, Setting, StartSourceRequest, StartSourceResponse, StopSourceRequest,
    StopSourceResponse, Text,
};
use mivia_plugin_sdk::{CallError, Plugin, Session};
use parking_lot::Mutex;
use tokio::task::JoinHandle;

use crate::image;

const ADDRESS: &str = "address";
const PASSWORD: &str = "password";
const POSITION: &str = "position";
const IMAGES: &str = "images";
const BETWEEN_IMAGES: Duration = Duration::from_millis(20);

pub(crate) struct Microscope {
    session: Session,
    active: Mutex<HashMap<String, JoinHandle<()>>>,
}

impl Microscope {
    pub(crate) fn new(session: Session) -> Self {
        Self {
            session,
            active: Mutex::default(),
        }
    }

    async fn connect(&self, request: &StartSourceRequest) -> Result<(), CallError> {
        let app = &self.session.app;
        let is_set = request.secrets.iter().any(|secret| secret.name == PASSWORD);
        let missing = Text::new("Enter the password.", "Geben Sie das Passwort ein.");
        let problem = (!is_set).then(|| Problem::new(ProblemKind::SignIn, missing));
        let connected = format!("Connected to {}", text(&request.options, ADDRESS));
        let status = SetStatusRequest {
            source_id: request.source_id.clone(),
            text: problem.is_none().then(|| connected.into()),
            problem: problem.clone(),
        };
        app.set_status(status).await?;
        match problem {
            Some(problem) => Err(CallError::Failed(problem)),
            None => Ok(()),
        }
    }

    fn on_check_settings(request: &CheckSettingsRequest) -> CheckSettingsResponse {
        if text(&request.settings, ADDRESS).is_empty() {
            let problem = FieldProblem {
                field: ADDRESS.to_owned(),
                text: Some("Enter the address of the microscope.".into()),
            };
            return CheckSettingsResponse {
                problems: vec![problem],
                ..Default::default()
            };
        }
        CheckSettingsResponse {
            text: Some("The microscope answers.".into()),
            ..Default::default()
        }
    }

    fn on_stop_source(&self, request: &StopSourceRequest) -> StopSourceResponse {
        let mut active = self.active.lock();
        if let Some(work) = active.remove(&request.source_id) {
            work.abort();
        }
        StopSourceResponse {}
    }
}

impl Plugin for Microscope {
    fn check_settings(
        &self,
        request: CheckSettingsRequest,
    ) -> impl Future<Output = Result<CheckSettingsResponse, CallError>> + Send {
        ready(Ok(Self::on_check_settings(&request)))
    }

    async fn start_source(
        &self,
        request: StartSourceRequest,
    ) -> Result<StartSourceResponse, CallError> {
        self.connect(&request).await?;
        let wanted = number(&request.options, IMAGES).unwrap_or(1.0);
        let work = take(self.session.clone(), request.source_id.clone(), wanted);
        let mut active = self.active.lock();
        if let Some(before) = active.insert(request.source_id, tokio::spawn(work)) {
            before.abort();
        }
        Ok(StartSourceResponse {})
    }

    fn stop_source(
        &self,
        request: StopSourceRequest,
    ) -> impl Future<Output = Result<StopSourceResponse, CallError>> + Send {
        ready(Ok(self.on_stop_source(&request)))
    }
}

async fn take(session: Session, source_id: String, wanted: f64) {
    if let Err(error) = take_all(&session, &source_id, wanted).await {
        let problem = Problem::new(ProblemKind::Connection, error.to_string());
        let status = SetStatusRequest {
            source_id,
            text: None,
            problem: Some(problem),
        };
        session.app.set_status(status).await.ok();
    }
}

async fn take_all(session: &Session, source_id: &str, wanted: f64) -> Result<(), CallError> {
    let mut taken = 0_u32;
    while f64::from(taken) < wanted {
        taken += 1;
        let staged_name = format!("{source_id}-{taken}.png");
        image::write_test_image(&session.outbox_dir.join(&staged_name))?;
        let image = AddSourceImageRequest {
            source_id: source_id.to_owned(),
            staged_name,
            file_name: format!("field-{taken}.png"),
            data: Some(ImageData {
                micrometers_per_pixel: Some(0.5),
                ..Default::default()
            }),
        };
        session.app.add_source_image(image).await?;
        let moved = SaveSettingsRequest {
            settings: vec![Setting::number(POSITION, f64::from(taken))],
            ..Default::default()
        };
        session.app.save_settings(moved).await?;
        tokio::time::sleep(BETWEEN_IMAGES).await;
    }
    let finished = FinishSourceSeriesRequest {
        source_id: source_id.to_owned(),
    };
    session.app.finish_source_series(finished).await?;
    Ok(())
}

fn find<'a>(settings: &'a [Setting], name: &str) -> Option<&'a Value> {
    let found = settings.iter().find(|setting| setting.name == name)?;
    found.value.as_ref()
}

fn text<'a>(settings: &'a [Setting], name: &str) -> &'a str {
    match find(settings, name) {
        Some(Value::Text(text)) => text,
        Some(Value::Number(_) | Value::Flag(_)) | None => "",
    }
}

fn number(settings: &[Setting], name: &str) -> Option<f64> {
    match find(settings, name) {
        Some(Value::Number(number)) => Some(*number),
        Some(Value::Text(_) | Value::Flag(_)) | None => None,
    }
}
