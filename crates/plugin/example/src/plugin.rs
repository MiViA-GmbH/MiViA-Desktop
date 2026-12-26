use std::sync::atomic::{AtomicU32, Ordering};

use mivia_plugin_sdk::v1::target::Target as On;
use mivia_plugin_sdk::v1::{
    Event, EventKind, GetAppRequest, ListFoldersRequest, NotifyRequest, RunCommandResponse,
    SaveImageRequest, Target,
};
use mivia_plugin_sdk::{CallError, Plugin, Session};
use serde_json::{Value, json};

use crate::{export, image};

pub(crate) struct Example {
    session: Session,
    taken: AtomicU32,
}

impl Example {
    pub(crate) fn new(session: Session) -> Self {
        Self {
            session,
            taken: AtomicU32::new(0),
        }
    }

    async fn overview(&self) -> Result<Value, CallError> {
        let app = &self.session.app;
        let info = app.get_app(GetAppRequest {}).await.map_err(failed)?;
        let answer = app.list_folders(ListFoldersRequest {}).await;
        let folders = answer.map_err(failed)?.folders.into_iter();
        let folders: Vec<Value> = folders
            .map(|folder| json!({ "id": folder.id, "name": folder.name }))
            .collect();
        Ok(json!({ "appVersion": info.version, "folders": folders }))
    }

    async fn capture(&self, payload: &Value) -> Result<Value, CallError> {
        let folder = payload
            .get("folderId")
            .and_then(Value::as_str)
            .ok_or_else(|| CallError::InvalidPayload("folderId is missing".to_owned()))?;
        let number = self.taken.fetch_add(1, Ordering::Relaxed) + 1;
        let staged_name = format!("capture-{number}.png");
        let path = self.session.staging_dir.join(&staged_name);
        image::write_test_image(&path).map_err(failed)?;
        let request = SaveImageRequest {
            folder_id: folder.to_owned(),
            staged_name,
            file_name: format!("example-{number}.png"),
        };
        let saved = self.session.app.save_image(request).await.map_err(failed)?;
        Ok(json!({ "fileName": saved.file_name }))
    }
}

impl Plugin for Example {
    async fn call(&self, method: &str, payload: Value) -> Result<Value, CallError> {
        match method {
            "overview" => self.overview().await,
            "capture" => self.capture(&payload).await,
            _ => Err(CallError::UnknownMethod),
        }
    }

    async fn event(&self, event: Event) -> Result<(), CallError> {
        if event.kind() != EventKind::SeriesFinished {
            return Ok(());
        }
        export::series(&self.session, &series_id(event.target)?).await
    }

    async fn command(
        &self,
        command: &str,
        target: Target,
    ) -> Result<RunCommandResponse, CallError> {
        if command != "export" {
            return Err(CallError::UnknownMethod);
        }
        export::series(&self.session, &series_id(Some(target))?).await?;
        let notice = NotifyRequest {
            title: "Example plugin".to_owned(),
            text: "The results are exported.".to_owned(),
            ..Default::default()
        };
        self.session.app.notify(notice).await.map_err(failed)?;
        Ok(RunCommandResponse::default())
    }
}

fn series_id(target: Option<Target>) -> Result<String, CallError> {
    match target.and_then(|target| target.target) {
        Some(On::SeriesId(id)) => Ok(id),
        _ => Err(CallError::InvalidPayload("a series is needed".to_owned())),
    }
}

pub(crate) fn failed(error: impl std::fmt::Display) -> CallError {
    CallError::Failed(error.to_string())
}
