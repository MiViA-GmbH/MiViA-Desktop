use std::sync::atomic::{AtomicU32, Ordering};

use mivia_plugin_sdk::v1::target::Target as On;
use mivia_plugin_sdk::v1::{
    CopyImageRequest, Event, EventKind, GetAppRequest, GetSeriesRequest, ListFoldersRequest,
    NotifyRequest, OpenRequest, OwnPlace, RunCommandResponse, SaveImageRequest,
    SendToWindowRequest, Target,
};
use mivia_plugin_sdk::{CallError, Plugin, Session};
use parking_lot::Mutex;
use serde_json::{Value, json};

use crate::{export, image};

pub(crate) struct Example {
    session: Session,
    taken: AtomicU32,
    chosen: Mutex<Option<String>>,
}

impl Example {
    pub(crate) fn new(session: Session) -> Self {
        Self {
            session,
            taken: AtomicU32::new(0),
            chosen: Mutex::new(None),
        }
    }

    async fn overview(&self) -> Result<Value, CallError> {
        let app = &self.session.app;
        let info = app.get_app(GetAppRequest {}).await?;
        let answer = app.list_folders(ListFoldersRequest {}).await;
        let folders = answer?.folders.into_iter();
        let folders: Vec<Value> = folders
            .map(|folder| json!({ "id": folder.id, "name": folder.name }))
            .collect();
        Ok(json!({ "appVersion": info.version, "folders": folders }))
    }

    async fn show(&self, series_id: String) -> Result<RunCommandResponse, CallError> {
        let app = &self.session.app;
        let series = app.get_series(GetSeriesRequest { series_id }).await?;
        let first = series.images.into_iter().next().unwrap_or_default();
        let copy = CopyImageRequest { image_id: first.id };
        let image = app.copy_image(copy).await?.image.unwrap_or_default();
        *self.chosen.lock() = Some(image.staged_name.clone());
        let window = Target {
            target: Some(On::Own(OwnPlace::Window.into())),
        };
        let window = OpenRequest {
            target: Some(window),
        };
        app.open(window).await?;
        let chosen = SendToWindowRequest {
            name: "chosen".to_owned(),
            payload_json: json!(image.staged_name).to_string(),
        };
        app.send_to_window(chosen).await?;
        Ok(RunCommandResponse::default())
    }

    async fn capture(&self, payload: &Value) -> Result<Value, CallError> {
        let folder = payload
            .get("folderId")
            .and_then(Value::as_str)
            .ok_or_else(|| CallError::InvalidPayload("folderId is missing".to_owned()))?;
        let number = self.taken.fetch_add(1, Ordering::Relaxed) + 1;
        let staged_name = format!("capture-{number}.png");
        let path = self.session.outbox_dir.join(&staged_name);
        image::write_test_image(&path)?;
        let request = SaveImageRequest {
            folder_id: folder.to_owned(),
            staged_name,
            file_name: format!("example-{number}.png"),
        };
        let saved = self.session.app.save_image(request).await?;
        let taken = SendToWindowRequest {
            name: "taken".to_owned(),
            payload_json: json!(number).to_string(),
        };
        self.session.app.send_to_window(taken).await?;
        Ok(json!({ "fileName": saved.file_name }))
    }
}

impl Plugin for Example {
    async fn call(&self, method: &str, payload: Value) -> Result<Value, CallError> {
        match method {
            "overview" => self.overview().await,
            "capture" => self.capture(&payload).await,
            "chosen" => Ok(json!(*self.chosen.lock())),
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
        if command == "show" {
            return self.show(series_id(Some(target))?).await;
        }
        if command != "export" {
            return Err(CallError::UnknownMethod);
        }
        export::series(&self.session, &series_id(Some(target))?).await?;
        let notice = NotifyRequest {
            title: Some("Example plugin".into()),
            text: Some("The results are exported.".into()),
            ..Default::default()
        };
        self.session.app.notify(notice).await?;
        Ok(RunCommandResponse::default())
    }
}

fn series_id(target: Option<Target>) -> Result<String, CallError> {
    match target.and_then(|target| target.target) {
        Some(On::SeriesId(id)) => Ok(id),
        _ => Err(CallError::InvalidPayload("a series is needed".to_owned())),
    }
}
