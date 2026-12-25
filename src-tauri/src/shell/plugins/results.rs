use std::collections::BTreeMap;

use mivia_plugin_sdk::v1::{Row, Table, Value, value};
use serde::Deserialize;
use serde_json::Value as Json;

#[derive(Debug, Default, PartialEq)]
pub(super) struct Parsed {
    pub(super) values: Vec<Value>,
    pub(super) tables: Vec<Table>,
    pub(super) pictures: Vec<(String, String)>,
}

#[derive(Deserialize)]
struct Cell {
    label: String,
    #[serde(default)]
    unit: Option<String>,
    value: Json,
}

#[derive(Deserialize)]
struct Rows {
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    headers: Vec<String>,
    data: Vec<Vec<Json>>,
}

#[derive(Deserialize)]
struct Picture {
    #[serde(default)]
    label: Option<String>,
    filename: String,
}

fn text(json: &Json) -> String {
    match json {
        Json::Null => String::new(),
        Json::String(text) => text.clone(),
        other @ (Json::Bool(_) | Json::Number(_) | Json::Array(_) | Json::Object(_)) => {
            other.to_string()
        }
    }
}

pub(super) fn parse(json: &str, labels: &BTreeMap<String, String>) -> Parsed {
    let shown = |key: &str| labels.get(key).cloned().unwrap_or_else(|| key.to_owned());
    let mut parsed = Parsed::default();
    let results: Vec<Json> = serde_json::from_str(json).unwrap_or_default();
    for result in results {
        match result.get("type").and_then(Json::as_str) {
            Some("data-table") => {
                let cells = result.get("data").cloned().unwrap_or_default();
                let cells: Vec<Cell> = serde_json::from_value(cells).unwrap_or_default();
                parsed.values.extend(cells.into_iter().map(|cell| Value {
                    label: shown(&cell.label),
                    key: cell.label,
                    unit: cell.unit.unwrap_or_default(),
                    value: Some(cell.value.as_f64().map_or_else(
                        || value::Value::Text(text(&cell.value)),
                        value::Value::Number,
                    )),
                }));
            }
            Some("multi-column-table") => {
                if let Ok(rows) = serde_json::from_value::<Rows>(result) {
                    parsed.tables.push(Table {
                        label: rows.label.as_deref().map(shown).unwrap_or_default(),
                        columns: rows.headers.iter().map(|header| shown(header)).collect(),
                        rows: rows.data.iter().map(|row| cells(row)).collect(),
                    });
                }
            }
            Some("image") => {
                if let Ok(picture) = serde_json::from_value::<Picture>(result) {
                    let label = picture.label.as_deref().map(shown).unwrap_or_default();
                    parsed.pictures.push((label, picture.filename));
                }
            }
            Some(_) | None => {}
        }
    }
    parsed
}

fn cells(row: &[Json]) -> Row {
    Row {
        cells: row.iter().map(text).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::{BTreeMap, Parsed, parse, value};

    #[test]
    fn values_tables_and_pictures_are_read_and_the_rest_is_left_out() {
        let labels = BTreeMap::from([("FERRITE".to_owned(), "Ferrite".to_owned())]);
        let parsed = parse(
            r#"[
                {"type":"data-table","data":[
                    {"label":"FERRITE","unit":"%","value":69.5},
                    {"label":"GRADE","value":"A"}]},
                {"type":"multi-column-table","label":"FERRITE","headers":["a","b"],"data":[[1,null],["x",2.5]]},
                {"type":"image","label":"FERRITE","filename":"r.png"},
                {"type":"histogram","data":[]},
                {"type":"image"},
                {"type":"new-kind"}
            ]"#,
            &labels,
        );
        let [ferrite, grade] = parsed.values.as_slice() else {
            panic!("{parsed:?}");
        };
        assert_eq!(
            (ferrite.key.as_str(), ferrite.label.as_str()),
            ("FERRITE", "Ferrite")
        );
        assert_eq!(ferrite.value, Some(value::Value::Number(69.5)));
        assert_eq!(grade.value, Some(value::Value::Text("A".to_owned())));
        assert_eq!(parsed.tables[0].rows[0].cells, ["1", ""]);
        assert_eq!(parsed.tables[0].rows[1].cells, ["x", "2.5"]);
        assert_eq!(
            parsed.pictures,
            [("Ferrite".to_owned(), "r.png".to_owned())]
        );
        assert_eq!(parse("not json", &labels), Parsed::default());
    }
}
