use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use mivia_plugin_sdk::{CallError, Plugin, Session};
use serde_json::{Value, json};

const SIZE: u32 = 256;

pub(crate) struct Camera {
    session: Session,
    taken: AtomicU32,
}

impl Camera {
    pub(crate) fn new(session: Session) -> Self {
        Self {
            session,
            taken: AtomicU32::new(0),
        }
    }

    async fn folders(&self) -> Result<Value, CallError> {
        let folders = self.session.app.folders().await.map_err(failed)?;
        let rows = folders
            .iter()
            .map(|folder| json!({ "id": folder.id, "name": folder.name }));
        Ok(Value::Array(rows.collect()))
    }

    async fn capture(&self, payload: &Value) -> Result<Value, CallError> {
        let folder = payload
            .get("folderId")
            .and_then(Value::as_str)
            .ok_or_else(|| CallError::InvalidPayload("folderId is missing".to_owned()))?;
        let number = self.taken.fetch_add(1, Ordering::Relaxed) + 1;
        let staged = format!("capture-{number}.png");
        write_test_image(&self.session.staging_dir.join(&staged)).map_err(failed)?;
        let saved = self
            .session
            .app
            .save_image(folder, &staged, &format!("example-{number}.png"))
            .await
            .map_err(failed)?;
        Ok(json!({ "fileName": saved }))
    }
}

impl Plugin for Camera {
    async fn call(&self, method: &str, payload: Value) -> Result<Value, CallError> {
        match method {
            "folders" => self.folders().await,
            "capture" => self.capture(&payload).await,
            _ => Err(CallError::UnknownMethod),
        }
    }
}

fn failed(error: impl std::fmt::Display) -> CallError {
    CallError::Failed(error.to_string())
}

fn write_test_image(path: &Path) -> Result<(), png::EncodingError> {
    let file = std::fs::File::create(path)?;
    let mut encoder = png::Encoder::new(file, SIZE, SIZE);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let pixels: Vec<u8> = (0..SIZE)
        .flat_map(|y| (0..SIZE).map(move |x| u8::try_from((x ^ y) & 0xff).unwrap_or_default()))
        .collect();
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&pixels)?;
    writer.finish()
}
