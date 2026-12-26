use std::collections::{BTreeMap, BTreeSet};

use mivia_domain::update::{Version, parse};
use mivia_plugin_sdk::v1::EventKind;
use mivia_plugin_sdk::{Capability, OLDEST_SDK_VERSION, SDK_VERSION};
use serde::{Deserialize, Serialize};

mod fields;
#[cfg(test)]
mod tests;

pub use fields::{Choice, Field, FieldKind};

const MAX_ID: usize = 40;
const MAX_PATH: usize = 200;
const MAX_EXTENSION: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub sdk: u32,
    pub exe: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<String>,
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub background: Vec<String>,
    #[serde(default)]
    pub commands: Vec<MenuCommand>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<Field>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub provides: Vec<Provided>,
    #[serde(default)]
    pub files: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MenuCommand {
    pub id: String,
    pub target: CommandTarget,
    pub title: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Provided {
    pub point: String,
    pub id: String,
    pub title: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<Field>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extensions: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CommandTarget {
    Folder,
    Series,
    Image,
    Report,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ManifestError {
    #[error("the manifest is not readable")]
    Unreadable,
    #[error("the manifest field {0} is not valid")]
    Invalid(&'static str),
    #[error("the plugin needs a newer app: {0}")]
    NewerApp(String),
    #[error("the plugin is too old for this app: SDK {0}")]
    OldPlugin(u32),
}

impl Manifest {
    pub fn read(bytes: &[u8]) -> Result<Self, ManifestError> {
        #[derive(Deserialize)]
        struct Head {
            sdk: u32,
        }
        let head: Head = serde_json::from_slice(bytes).map_err(|_| ManifestError::Unreadable)?;
        if head.sdk > SDK_VERSION {
            return Err(ManifestError::NewerApp(format!("SDK {}", head.sdk)));
        }
        if head.sdk < OLDEST_SDK_VERSION {
            return Err(ManifestError::OldPlugin(head.sdk));
        }
        let manifest: Self = serde_json::from_slice(bytes).map_err(|error| unread(&error))?;
        manifest.check()?;
        Ok(manifest)
    }

    pub fn version(&self) -> Option<Version> {
        parse(&self.version)
    }

    pub fn capabilities(&self) -> Vec<Capability> {
        self.capabilities
            .iter()
            .filter_map(|name| Capability::parse(name))
            .collect()
    }

    pub fn provides(&self, point: Capability, id: &str) -> bool {
        self.provides
            .iter()
            .any(|provided| provided.point == point.as_str() && provided.id == id)
    }

    pub fn supported_by(&self, app: &[Capability]) -> Result<(), ManifestError> {
        let missing = |capability: &Capability| !app.contains(capability);
        match self.capabilities().into_iter().find(missing) {
            Some(capability) => Err(ManifestError::NewerApp(capability.as_str().to_owned())),
            None => Ok(()),
        }
    }

    pub fn wakes_for(&self, kind: EventKind) -> bool {
        self.background
            .iter()
            .any(|name| event_kind(name) == Some(kind))
    }

    fn check(&self) -> Result<(), ManifestError> {
        if let Some(name) = self.unknown_name() {
            return Err(ManifestError::NewerApp(name));
        }
        let window = self.window.as_ref();
        let checks = [
            (is_id(&self.id), "id"),
            (!self.name.trim().is_empty(), "name"),
            (self.version().is_some(), "version"),
            (self.files.keys().all(|path| is_path(path)), "files"),
            (self.is_exe(), "exe"),
            (window.is_none_or(|path| self.has_window(path)), "window"),
            (self.events_are_covered(), "background"),
            (self.commands_are_covered(), "commands"),
            (self.settings_are_covered(), "settings"),
            (self.provides_are_covered(), "provides"),
        ];
        match checks.iter().find(|(valid, _)| !valid) {
            Some((_, field)) => Err(ManifestError::Invalid(field)),
            None => Ok(()),
        }
    }

    fn unknown_name(&self) -> Option<String> {
        let capability = |name: &&String| Capability::parse(name).is_none();
        let event = |name: &&String| event_kind(name) != Some(EventKind::SeriesFinished);
        let command = |command: &&MenuCommand| command.target == CommandTarget::Unknown;
        let point = |point: &&Provided| Capability::parse(&point.point).is_none();
        let options = self.provides.iter().flat_map(|provided| &provided.options);
        let mut fields = self.settings.iter().chain(options);
        let names = [
            self.capabilities.iter().find(capability).cloned(),
            self.background.iter().find(event).cloned(),
            self.commands.iter().find(command).map(|c| c.id.clone()),
            self.provides.iter().find(point).map(|p| p.point.clone()),
            fields
                .find(|field| field.kind == FieldKind::Unknown)
                .map(|field| field.name.clone()),
        ];
        names.into_iter().flatten().next()
    }

    fn declares(&self, capability: Capability) -> bool {
        self.capabilities
            .iter()
            .any(|name| name == capability.as_str())
    }

    fn is_exe(&self) -> bool {
        let name = self.exe.strip_suffix(".exe").unwrap_or_default();
        !name.is_empty() && !name.contains('/') && self.files.contains_key(&self.exe)
    }

    fn has_window(&self, path: &str) -> bool {
        self.declares(Capability::UiWindow) && self.files.contains_key(path)
    }

    fn events_are_covered(&self) -> bool {
        self.background.iter().all(|name| {
            event_kind(name)
                .and_then(Capability::for_event)
                .is_some_and(|needed| self.declares(needed))
        })
    }

    fn commands_are_covered(&self) -> bool {
        self.commands.is_empty()
            || self.declares(Capability::UiCommand)
                && self
                    .commands
                    .iter()
                    .all(|command| is_id(&command.id) && command.title.contains_key("en"))
    }

    fn settings_are_covered(&self) -> bool {
        self.settings.is_empty()
            || self.declares(Capability::SettingsOwn) && fields::are_valid(&self.settings)
    }

    fn provides_are_covered(&self) -> bool {
        let ids: BTreeSet<&str> = self.provides.iter().map(|p| p.id.as_str()).collect();
        ids.len() == self.provides.len() && self.provides.iter().all(|p| self.is_covered(p))
    }

    fn is_covered(&self, provided: &Provided) -> bool {
        let Some(point) = Capability::parse(&provided.point) else {
            return false;
        };
        let icon = provided.icon.as_ref();
        let has_password = |field: &Field| field.kind == FieldKind::Password;
        let reads_files = point == Capability::FormatProvide;
        let rules = [
            point.is_provided(),
            self.declares(point),
            is_id(&provided.id),
            provided.title.contains_key("en"),
            icon.is_none_or(|path| self.files.contains_key(path)),
            fields::are_valid(&provided.options),
            point == Capability::SourceProvide || !provided.options.iter().any(has_password),
            reads_files != provided.extensions.is_empty(),
            provided.extensions.iter().all(|text| is_extension(text)),
        ];
        rules.iter().all(|holds| *holds)
    }
}

fn unread(error: &serde_json::Error) -> ManifestError {
    let text = error.to_string();
    if text.starts_with("unknown field") {
        ManifestError::NewerApp(text)
    } else {
        ManifestError::Unreadable
    }
}

fn event_kind(name: &str) -> Option<EventKind> {
    let name = name.to_ascii_uppercase().replace('.', "_");
    EventKind::from_str_name(&format!("EVENT_KIND_{name}"))
}

fn is_id(text: &str) -> bool {
    let plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
    text.len() <= MAX_ID
        && text.starts_with(|first: char| first.is_ascii_lowercase())
        && text.bytes().all(plain)
}

fn is_extension(text: &str) -> bool {
    let plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    (1..=MAX_EXTENSION).contains(&text.len()) && text.bytes().all(plain)
}

fn is_path(path: &str) -> bool {
    let plain = |byte: u8| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_' | b'.')
    };
    let part = |part: &str| {
        let starts_plain = part.starts_with(|first: char| first.is_ascii_alphanumeric());
        let rules = [
            starts_plain,
            !part.ends_with('.'),
            part.bytes().all(plain),
            !is_device(part),
        ];
        rules.iter().all(|holds| *holds)
    };
    path.len() <= MAX_PATH && path.split('/').all(part)
}

fn is_device(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part);
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix)
            .is_some_and(|rest| rest.len() == 1 && rest.bytes().all(|byte| byte.is_ascii_digit()))
    };
    matches!(stem, "con" | "prn" | "aux" | "nul") || numbered("com") || numbered("lpt")
}
