use std::collections::BTreeMap;

use mivia_plugin_host::{Field, FieldKind, PackageError};
use mivia_ports::ipc::error::{AppError, AppErrorKind};
use mivia_ports::ipc::plugins::{FieldChoice, FieldInput, FieldKindView, FieldValue, FieldView};
use serde_json::Value as Json;

use super::kept::{Sealed, Values};
use super::manage::failed;
use crate::shell::cx::Cx;

type Titles = BTreeMap<String, String>;

pub(super) fn title(titles: &Titles, language: &str) -> String {
    let found = titles.get(language).or_else(|| titles.get("en"));
    found.cloned().unwrap_or_default()
}

fn invalid(field: &str) -> AppError {
    let text = format!("the field {field} is not valid");
    AppError::new(
        AppErrorKind::Validation,
        Some("pluginField"),
        text,
        "plugins",
    )
}

fn shown(value: &Json) -> Option<FieldValue> {
    match value {
        Json::String(text) => Some(FieldValue::Text(text.clone())),
        Json::Number(number) => number.as_f64().map(FieldValue::Number),
        Json::Bool(flag) => Some(FieldValue::Flag(*flag)),
        Json::Null | Json::Array(_) | Json::Object(_) => None,
    }
}

pub(super) fn views(
    fields: &[Field],
    values: &Values,
    secrets: &Sealed,
    language: &str,
) -> Vec<FieldView> {
    let view = |field: &Field| {
        let kind = match field.kind {
            FieldKind::Text => FieldKindView::Text,
            FieldKind::Number => FieldKindView::Number,
            FieldKind::Password => FieldKindView::Password,
            FieldKind::Choice => FieldKindView::Choice,
            FieldKind::Switch => FieldKindView::Switch,
            FieldKind::Folder => FieldKindView::Folder,
            FieldKind::Unknown => return None,
        };
        let value = values.get(&field.name).or(field.default.as_ref());
        Some(FieldView {
            name: field.name.clone(),
            kind,
            title: title(&field.title, language),
            hint: Some(title(&field.hint, language)).filter(|hint| !hint.is_empty()),
            required: field.required,
            choices: field
                .choices
                .iter()
                .map(|choice| FieldChoice {
                    value: choice.value.clone(),
                    title: title(&choice.title, language),
                })
                .collect(),
            value: value.and_then(shown),
            is_saved: secrets.has(&field.name),
        })
    };
    fields.iter().filter_map(view).collect()
}

fn accept(field: &Field, value: FieldValue, cx: &Cx) -> Option<Json> {
    match (field.kind, value) {
        (FieldKind::Text, FieldValue::Text(text)) => Some(text.trim().into()),
        (FieldKind::Number, FieldValue::Number(number)) if number.is_finite() => {
            Some(number.into())
        }
        (FieldKind::Switch, FieldValue::Flag(flag)) => Some(flag.into()),
        (FieldKind::Choice, FieldValue::Text(text)) => {
            let is_known = field.choices.iter().any(|choice| choice.value == text);
            is_known.then(|| text.into())
        }
        (FieldKind::Folder, FieldValue::Text(pick)) => {
            cx.setup.pick(&pick).map(|path| path.to_string().into())
        }
        (
            FieldKind::Text
            | FieldKind::Number
            | FieldKind::Password
            | FieldKind::Choice
            | FieldKind::Switch
            | FieldKind::Folder
            | FieldKind::Unknown,
            FieldValue::Text(_) | FieldValue::Number(_) | FieldValue::Flag(_),
        ) => None,
    }
}

fn is_cleared(field: &Field, value: &FieldValue) -> bool {
    let may_be_empty = matches!(field.kind, FieldKind::Number | FieldKind::Choice);
    may_be_empty && *value == FieldValue::Text(String::new())
}

fn is_filled(field: &Field, values: &Values, secrets: &Sealed) -> bool {
    if field.kind == FieldKind::Password {
        return secrets.has(&field.name);
    }
    values.get(&field.name).is_some_and(|value| *value != "")
}

pub(super) fn add_defaults(fields: &[Field], values: &mut Values) {
    for field in fields {
        if let Some(default) = field.default.clone() {
            values.entry(field.name.clone()).or_insert(default);
        }
    }
}

pub(super) fn fill(
    fields: &[Field],
    inputs: Vec<FieldInput>,
    (values, secrets): (&mut Values, &mut Sealed),
    cx: &Cx,
) -> Result<(), AppError> {
    for input in inputs {
        let field = fields.iter().find(|field| field.name == input.name);
        let field = field.ok_or_else(|| invalid(&input.name))?;
        if let (FieldKind::Password, FieldValue::Text(text)) = (field.kind, &input.value) {
            let sealed = secrets.set(&field.name, text);
            sealed.map_err(|error| failed(PackageError::Io(error).into()))?;
            continue;
        }
        if is_cleared(field, &input.value) {
            values.remove(&field.name);
            continue;
        }
        let value = accept(field, input.value, cx).ok_or_else(|| invalid(&field.name))?;
        values.insert(field.name.clone(), value);
    }
    add_defaults(fields, values);
    for field in fields {
        if field.required && !is_filled(field, values, secrets) {
            return Err(invalid(&field.name));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Field, FieldKind, FieldValue, Values, add_defaults, is_cleared};

    fn field(kind: FieldKind) -> Field {
        Field {
            name: "port".to_owned(),
            kind,
            title: [("en".to_owned(), "Port".to_owned())].into(),
            hint: [].into(),
            required: false,
            default: None,
            choices: Vec::new(),
        }
    }

    #[test]
    fn a_default_fills_only_what_was_never_saved() {
        let fields = [
            Field {
                default: Some("8080".into()),
                ..field(FieldKind::Text)
            },
            Field {
                name: "address".to_owned(),
                ..field(FieldKind::Text)
            },
        ];
        let mut values = Values::new();
        add_defaults(&fields, &mut values);
        assert_eq!(values, [("port".to_owned(), "8080".into())].into());
        let saved: Values = [("port".to_owned(), "".into())].into();
        let mut values = saved.clone();
        add_defaults(&fields, &mut values);
        assert_eq!(values, saved);
    }

    #[test]
    fn an_empty_number_or_choice_is_cleared() {
        let empty = FieldValue::Text(String::new());
        assert!(is_cleared(&field(FieldKind::Number), &empty));
        assert!(is_cleared(&field(FieldKind::Choice), &empty));
        assert!(!is_cleared(&field(FieldKind::Text), &empty));
        assert!(!is_cleared(
            &field(FieldKind::Number),
            &FieldValue::Number(1.0)
        ));
    }
}
