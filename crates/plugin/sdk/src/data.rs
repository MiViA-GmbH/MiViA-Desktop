use std::fmt;

use crate::v1::part::Part as Content;
use crate::v1::setting::Value as Set;
use crate::v1::{ImageResult, Part, Picture, Problem, ProblemKind, Secret, Setting, Text, Value};

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Secret")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl Text {
    pub fn new(en: impl Into<String>, de: impl Into<String>) -> Self {
        Self {
            en: en.into(),
            de: de.into(),
        }
    }

    pub fn shown(&self, language: &str) -> &str {
        if language == "de" && !self.de.is_empty() {
            &self.de
        } else {
            &self.en
        }
    }
}

impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self::new(text, "")
    }
}

impl From<String> for Text {
    fn from(text: String) -> Self {
        Self::new(text, "")
    }
}

impl Problem {
    pub fn new(kind: ProblemKind, text: impl Into<Text>) -> Self {
        Self {
            kind: kind.into(),
            text: Some(text.into()),
        }
    }

    pub fn shown(&self, language: &str) -> &str {
        self.text.as_ref().map_or("", |text| text.shown(language))
    }
}

impl Setting {
    pub fn text(name: &str, text: impl Into<String>) -> Self {
        Self::with(name, Set::Text(text.into()))
    }

    pub fn number(name: &str, number: f64) -> Self {
        Self::with(name, Set::Number(number))
    }

    pub fn flag(name: &str, flag: bool) -> Self {
        Self::with(name, Set::Flag(flag))
    }

    fn with(name: &str, value: Set) -> Self {
        Self {
            name: name.to_owned(),
            value: Some(value),
        }
    }
}

impl From<Content> for Part {
    fn from(content: Content) -> Self {
        Self {
            part: Some(content),
            row: None,
        }
    }
}

impl ImageResult {
    pub fn values(&self) -> impl Iterator<Item = &Value> {
        self.contents()
            .filter_map(|content| {
                let Content::Values(values) = content else {
                    return None;
                };
                Some(&values.values)
            })
            .flatten()
    }

    pub fn pictures(&self) -> impl Iterator<Item = &Picture> {
        self.contents().filter_map(|content| {
            let Content::Picture(picture) = content else {
                return None;
            };
            Some(picture)
        })
    }

    fn contents(&self) -> impl Iterator<Item = &Content> {
        self.parts.iter().filter_map(|part| part.part.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use crate::v1::{CheckSettingsRequest, Secret};

    #[test]
    fn a_secret_is_never_written_out() {
        let request = CheckSettingsRequest {
            secrets: vec![Secret {
                name: "token".to_owned(),
                text: "hunter2".to_owned(),
            }],
            ..Default::default()
        };
        let shown = format!("{request:?}");
        assert!(shown.contains("token"));
        assert!(!shown.contains("hunter2"));
    }
}
