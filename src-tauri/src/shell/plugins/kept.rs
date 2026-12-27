use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::Path;

use mivia_plugin_host::PackageError;
use mivia_plugin_sdk::v1::setting::Value as Set;
use mivia_plugin_sdk::v1::{Secret, Setting};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use tauri::AppHandle;

use super::{Plugins, UseError, blocking};

const FILE: &str = "settings.json";
pub(super) const DELIVERED: &str = "delivered.json";
const MAX_BYTES: usize = 1024 * 1024;

pub(super) type Values = BTreeMap<String, Json>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Sealed(BTreeMap<String, Vec<u8>>);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Settings {
    pub(super) values: Values,
    pub(super) secrets: Sealed,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Kept {
    #[serde(flatten)]
    pub(super) settings: Settings,
    pub(super) sources: BTreeMap<String, KeptSource>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct KeptSource {
    pub(super) provider: String,
    #[serde(flatten)]
    pub(super) settings: Settings,
}

impl Sealed {
    pub(super) fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    pub(super) fn set(&mut self, name: &str, text: &str) -> io::Result<()> {
        let sealed = mivia_os::protect(text.as_bytes())?;
        self.0.insert(name.to_owned(), sealed);
        Ok(())
    }

    pub(super) fn copy(&mut self, from: &Self, name: &str) {
        if let Some(sealed) = from.0.get(name) {
            self.0.insert(name.to_owned(), sealed.clone());
        }
    }

    pub(super) fn remove(&mut self, name: &str) {
        self.0.remove(name);
    }

    pub(super) fn open(&self, name: &str) -> Option<Secret> {
        let plain = mivia_os::unprotect(self.0.get(name)?);
        let plain = plain.inspect_err(|error| tracing::warn!(%error, "plugin.secretUnreadable"));
        Some(Secret {
            name: name.to_owned(),
            text: String::from_utf8(plain.ok()?).ok()?,
        })
    }

    pub(super) fn open_all(&self) -> Vec<Secret> {
        self.0.keys().filter_map(|name| self.open(name)).collect()
    }
}

pub(super) fn settings(values: &Values) -> Vec<Setting> {
    let setting = |(name, value): (&String, &Json)| {
        let value = match value {
            Json::String(text) => Set::Text(text.clone()),
            Json::Number(number) => Set::Number(number.as_f64()?),
            Json::Bool(flag) => Set::Flag(*flag),
            Json::Null | Json::Array(_) | Json::Object(_) => return None,
        };
        Some(Setting {
            name: name.clone(),
            value: Some(value),
        })
    };
    values.iter().filter_map(setting).collect()
}

pub(super) fn value(setting: Setting) -> (String, Option<Json>) {
    let value = setting.value.map(|value| match value {
        Set::Text(text) => text.into(),
        Set::Number(number) => number.into(),
        Set::Flag(flag) => flag.into(),
    });
    (setting.name, value)
}

pub(super) fn read_file<T: DeserializeOwned>(file: &Path) -> io::Result<Option<T>> {
    match std::fs::read(file) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub(super) fn replace_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let next = path.with_extension("next");
    let mut file = std::fs::File::create(&next)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(next, path)
}

fn remove(file: &Path) -> io::Result<()> {
    match std::fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        Ok(()) | Err(_) => Ok(()),
    }
}

impl Plugins {
    pub(super) fn kept(&self, id: &str) -> io::Result<Kept> {
        let kept = read_file(&self.data_dir(id).join(FILE))?;
        Ok(kept.unwrap_or_default())
    }

    fn change(&self, id: &str, change: impl FnOnce(&mut Kept) -> io::Result<()>) -> io::Result<()> {
        let _one_at_a_time = self.keeping.lock();
        let mut kept = self.kept(id)?;
        change(&mut kept)?;
        let bytes = serde_json::to_vec(&kept)?;
        if bytes.len() > MAX_BYTES {
            return Err(io::Error::other("the settings of the plugin are too large"));
        }
        replace_file(&self.data_dir(id).join(FILE), &bytes)
    }

    pub(super) fn forget(&self, id: &str) -> io::Result<()> {
        let folder = self.data_dir(id);
        let settings = remove(&folder.join(FILE));
        remove(&folder.join(DELIVERED)).and(settings)
    }
}

pub(super) fn is_broken(error: &UseError) -> bool {
    let UseError::Package(PackageError::Io(error)) = error else {
        return false;
    };
    matches!(
        error.kind(),
        io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof
    )
}

pub(super) async fn read(app: &AppHandle, id: &str) -> Result<Kept, UseError> {
    let id = id.to_owned();
    let kept = blocking(app, move |plugins| plugins.kept(&id)).await?;
    Ok(kept.map_err(PackageError::Io)?)
}

pub(super) async fn change(
    app: &AppHandle,
    id: &str,
    change: impl FnOnce(&mut Kept) -> io::Result<()> + Send + 'static,
) -> Result<(), UseError> {
    let id = id.to_owned();
    let changed = blocking(app, move |plugins| plugins.change(&id, change)).await?;
    Ok(changed.map_err(PackageError::Io)?)
}

#[cfg(test)]
mod tests {
    use super::{Kept, KeptSource, PackageError, Plugins, Settings, is_broken};

    #[test]
    fn a_plugin_is_held_until_its_files_are_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let plugins = Plugins::new(dir.path());
        plugins.hold("a");
        assert!(plugins.is_held("a"));
        assert!(!plugins.is_held("b"));
        plugins.release_hold("a");
        assert!(!plugins.is_held("a"));
    }

    #[test]
    fn files_of_earlier_versions_are_still_read() {
        let file = r#"{"values":{"port":80},"secrets":{"token":[1]},
            "sources":{"7":{"provider":"camera","values":{"a":true},"secrets":{}}}}"#;
        let kept: Kept = serde_json::from_str(file).unwrap();
        assert_eq!(kept.settings.values["port"], 80);
        assert!(kept.settings.secrets.has("token"));
        assert_eq!(kept.sources["7"].settings.values["a"], true);
        let again = serde_json::to_value(&kept).unwrap();
        let before: serde_json::Value = serde_json::from_str(file).unwrap();
        assert_eq!(again, before);
    }

    #[test]
    fn values_and_secrets_are_kept_together() {
        let dir = tempfile::tempdir().unwrap();
        let plugins = Plugins::new(dir.path());
        assert_eq!(plugins.kept("a").unwrap(), Kept::default());
        plugins
            .change("a", |kept| {
                kept.settings.values.insert("port".to_owned(), 80.into());
                kept.settings.secrets.set("token", "hunter2")?;
                let source = KeptSource {
                    provider: "camera".to_owned(),
                    settings: Settings::default(),
                };
                kept.sources.insert("7".to_owned(), source);
                Ok(())
            })
            .unwrap();
        let kept = plugins.kept("a").unwrap();
        assert_eq!(kept.settings.secrets.open("token").unwrap().text, "hunter2");
        assert_eq!(kept.settings.secrets.open_all().len(), 1);
        assert_eq!(super::settings(&kept.settings.values).len(), 1);
        let file = plugins.data_dir("a").join(super::FILE);
        assert!(!std::fs::read_to_string(&file).unwrap().contains("hunter2"));
        assert_eq!(plugins.kept("b").unwrap(), Kept::default());

        let failed = plugins.change("a", |kept| {
            kept.settings.values.clear();
            Err(std::io::Error::other("no"))
        });
        assert!(failed.is_err());
        let large = "x".repeat(super::MAX_BYTES);
        let failed = plugins.change("a", |kept| {
            kept.settings
                .values
                .insert("large".to_owned(), large.into());
            Ok(())
        });
        assert!(failed.is_err());
        assert_eq!(plugins.kept("a").unwrap(), kept);

        std::fs::write(&file, "broken").unwrap();
        let broken = PackageError::Io(plugins.kept("a").unwrap_err());
        assert!(is_broken(&broken.into()));
        let locked = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(!is_broken(&PackageError::Io(locked).into()));
        let delivered = plugins.data_dir("a").join(super::DELIVERED);
        std::fs::write(&delivered, "{}").unwrap();
        assert!(plugins.change("a", |_| Ok(())).is_err());
        plugins.forget("a").unwrap();
        assert!(!delivered.exists());
        plugins.forget("a").unwrap();
        assert_eq!(plugins.kept("a").unwrap(), Kept::default());
    }
}
