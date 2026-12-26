use std::collections::HashMap;
use std::future::{Future, ready};
use std::time::Duration;

use mivia_plugin_sdk::v1::setting::Value;
use mivia_plugin_sdk::v1::{
    AddSourceImageRequest, CheckSettingsRequest, CheckSettingsResponse, FieldProblem,
    FinishSourceSeriesRequest, GetSecretRequest, GetSettingsRequest, Problem, ProblemKind,
    SaveSettingsRequest, SetStatusRequest, Setting, StartSourceRequest, StartSourceResponse,
    StopSourceRequest, StopSourceResponse,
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

    async fn connect(&self, source_id: &str) -> Result<(), CallError> {
        let app = &self.session.app;
        let own = app.get_settings(GetSettingsRequest {}).await;
        let own = own.map_err(failed)?.settings;
        let password = GetSecretRequest {
            name: PASSWORD.to_owned(),
        };
        let password = app.get_secret(password).await.map_err(failed)?;
        let is_set = password.secret.is_some();
        let mut status = SetStatusRequest {
            source_id: source_id.to_owned(),
            text: format!("Connected to {}", text(&own, ADDRESS)),
            problem: None,
        };
        if !is_set {
            let text = "The microscope needs a password.".to_owned();
            status.text.clone_from(&text);
            status.problem = Some(Problem {
                kind: ProblemKind::SignIn.into(),
                text,
            });
        }
        app.set_status(status).await.map_err(failed)?;
        if is_set {
            Ok(())
        } else {
            Err(CallError::Failed("the password is missing".to_owned()))
        }
    }

    fn on_check_settings(request: &CheckSettingsRequest) -> CheckSettingsResponse {
        if text(&request.settings, ADDRESS).is_empty() {
            let problem = FieldProblem {
                field: ADDRESS.to_owned(),
                text: "Enter the address of the microscope.".to_owned(),
            };
            return CheckSettingsResponse {
                problems: vec![problem],
                ..Default::default()
            };
        }
        CheckSettingsResponse {
            text: "The microscope answers.".to_owned(),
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
        self.connect(&request.source_id).await?;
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
        let text = error.to_string();
        let status = SetStatusRequest {
            source_id,
            text: text.clone(),
            problem: Some(Problem {
                kind: ProblemKind::Connection.into(),
                text,
            }),
        };
        session.app.set_status(status).await.ok();
    }
}

async fn take_all(session: &Session, source_id: &str, wanted: f64) -> Result<(), CallError> {
    let mut taken = 0_u32;
    while f64::from(taken) < wanted {
        taken += 1;
        let staged_name = format!("{source_id}-{taken}.png");
        image::write_test_image(&session.staging_dir.join(&staged_name)).map_err(failed)?;
        let image = AddSourceImageRequest {
            source_id: source_id.to_owned(),
            staged_name,
            file_name: format!("field-{taken}.png"),
        };
        session.app.add_source_image(image).await.map_err(failed)?;
        let moved = SaveSettingsRequest {
            settings: vec![Setting::number(POSITION, f64::from(taken))],
            ..Default::default()
        };
        session.app.save_settings(moved).await.map_err(failed)?;
        tokio::time::sleep(BETWEEN_IMAGES).await;
    }
    let finished = FinishSourceSeriesRequest {
        source_id: source_id.to_owned(),
    };
    session
        .app
        .finish_source_series(finished)
        .await
        .map_err(failed)?;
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

fn failed(error: impl std::fmt::Display) -> CallError {
    CallError::Failed(error.to_string())
}
