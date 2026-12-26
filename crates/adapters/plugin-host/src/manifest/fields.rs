use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::is_id;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Field {
    pub name: String,
    pub kind: FieldKind,
    pub title: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hint: BTreeMap<String, String>,
    #[serde(default)]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<Choice>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FieldKind {
    Text,
    Number,
    Password,
    Choice,
    Switch,
    Folder,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Choice {
    pub value: String,
    pub title: BTreeMap<String, String>,
}

impl Field {
    fn is_valid(&self) -> bool {
        let is_choice = self.kind == FieldKind::Choice;
        let rules = [
            is_id(&self.name),
            self.title.contains_key("en"),
            is_choice != self.choices.is_empty(),
            self.choices.iter().all(|c| c.title.contains_key("en")),
            self.default
                .as_ref()
                .is_none_or(|value| self.accepts(value)),
        ];
        rules.iter().all(|holds| *holds)
    }

    fn accepts(&self, value: &serde_json::Value) -> bool {
        match self.kind {
            FieldKind::Text => value.is_string(),
            FieldKind::Number => value.is_number(),
            FieldKind::Switch => value.is_boolean(),
            FieldKind::Choice => self.choices.iter().any(|choice| *value == *choice.value),
            FieldKind::Password | FieldKind::Folder | FieldKind::Unknown => false,
        }
    }
}

pub(super) fn are_valid(fields: &[Field]) -> bool {
    let names: BTreeSet<&str> = fields.iter().map(|field| field.name.as_str()).collect();
    names.len() == fields.len() && fields.iter().all(Field::is_valid)
}
