use std::path::{Path, PathBuf};

use mivia_ports::server::{LabelsFetch, ServerApi, ServerError};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tempfile::NamedTempFile;

const SNAPSHOT_EN: &str = include_str!("../labels/core.en.json");
const SNAPSHOT_DE: &str = include_str!("../labels/core.de.json");

#[derive(Debug)]
pub enum LabelsError {
    Server(ServerError),
    Invalid,
    Io(std::io::Error),
}

#[derive(Deserialize, Serialize)]
struct Cached {
    etag: Option<String>,
    labels: Value,
}

pub struct ModelLabels {
    dir: PathBuf,
}

fn snapshot(lang: &str) -> Value {
    let text = if lang == "de" {
        SNAPSHOT_DE
    } else {
        SNAPSHOT_EN
    };
    serde_json::from_str(text).unwrap_or_default()
}

fn accepted(body: &[u8], snapshot: &Value) -> Option<Value> {
    let Value::Object(fresh) = serde_json::from_slice::<Value>(body).ok()? else {
        return None;
    };
    let has_models = fresh
        .get("model")
        .and_then(Value::as_object)
        .is_some_and(|models| !models.is_empty());
    if !has_models {
        return None;
    }
    let known = snapshot.as_object()?;
    let kept: Map<String, Value> = fresh
        .into_iter()
        .filter(|(key, _)| known.contains_key(key))
        .collect();
    Some(Value::Object(kept))
}

fn merge(base: &mut Value, overlay: Value) {
    match (base, overlay) {
        (Value::Object(base), Value::Object(overlay)) => {
            for (key, value) in overlay {
                merge(base.entry(key).or_insert(Value::Null), value);
            }
        }
        (base, overlay) => *base = overlay,
    }
}

impl ModelLabels {
    pub fn new(data_dir: &Path, host: &str) -> Self {
        Self {
            dir: data_dir.join("i18n").join(host),
        }
    }

    fn file(&self, lang: &str) -> PathBuf {
        self.dir.join(format!("labels.{lang}.json"))
    }

    fn cached(&self, lang: &str) -> Option<Cached> {
        let bytes = std::fs::read(self.file(lang)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    fn store(&self, lang: &str, cached: &Cached) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let mut file = NamedTempFile::new_in(&self.dir)?;
        serde_json::to_writer(&mut file, cached)?;
        file.persist(self.file(lang))?;
        Ok(())
    }

    pub fn served(&self, lang: &str) -> Value {
        let mut labels = snapshot(lang);
        if let Some(cached) = self.cached(lang) {
            merge(&mut labels, cached.labels);
        }
        labels
    }

    pub async fn refresh(&self, server: &dyn ServerApi, lang: &str) -> Result<bool, LabelsError> {
        let known = self.cached(lang);
        let etag = known.as_ref().and_then(|cached| cached.etag.clone());
        let fetched = server
            .model_labels(lang, etag)
            .await
            .map_err(LabelsError::Server)?;
        let LabelsFetch::Fresh { body, etag } = fetched else {
            return Ok(false);
        };
        let labels = accepted(&body, &snapshot(lang)).ok_or(LabelsError::Invalid)?;
        let changed = known.is_none_or(|known| known.labels != labels);
        self.store(lang, &Cached { etag, labels })
            .map_err(LabelsError::Io)?;
        Ok(changed)
    }
}
