use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer};
use serde_json::Value as Json;

fn plain<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(from: D) -> Result<T, D::Error> {
    Ok(Option::deserialize(from)?.unwrap_or_default())
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub(super) enum Shown {
    DataTable { data: Vec<Item> },
    MultiColumnTable(Table),
    Image(Image),
    Histogram(Histogram),
    BarChart(BarChart),
    XyChart(XyChart),
    RawFeature(RawFeature),
    Message(Message),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Item {
    pub(super) label: String,
    pub(super) value: Json,
    #[serde(default, deserialize_with = "plain")]
    pub(super) unit: String,
    #[serde(default, deserialize_with = "plain")]
    pub(super) label_tooltip: String,
    #[serde(default, deserialize_with = "plain")]
    pub(super) group: String,
    #[serde(default, deserialize_with = "plain")]
    pub(super) color: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Table {
    #[serde(default, deserialize_with = "plain")]
    pub(super) label: String,
    #[serde(default, deserialize_with = "plain")]
    pub(super) headers: Vec<String>,
    #[serde(default, alias = "unit", deserialize_with = "plain")]
    pub(super) units: Vec<Option<String>>,
    #[serde(default, deserialize_with = "plain")]
    pub(super) row_colors: Vec<Option<String>>,
    pub(super) data: Vec<Vec<Json>>,
}

#[derive(Deserialize)]
pub(super) struct Image {
    #[serde(default, deserialize_with = "plain")]
    pub(super) label: String,
    pub(super) filename: String,
    #[serde(default)]
    pub(super) legend: Json,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Histogram {
    #[serde(default, deserialize_with = "plain")]
    pub(super) label: String,
    #[serde(default, deserialize_with = "plain")]
    pub(super) x_label: String,
    #[serde(default, deserialize_with = "plain")]
    pub(super) y_label: String,
    #[serde(default, deserialize_with = "plain")]
    pub(super) unit: String,
    pub(super) data: Vec<Bin>,
}

#[derive(Deserialize)]
pub(super) struct Bin {
    pub(super) x: Position,
    pub(super) y: f64,
    #[serde(default, deserialize_with = "plain")]
    pub(super) color: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Position {
    Number(f64),
    Text(String),
    Range(f64, f64),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct BarChart {
    pub(super) keys: Vec<String>,
    pub(super) data: Vec<Bars>,
    #[serde(default, deserialize_with = "plain")]
    pub(super) x_label: String,
    #[serde(default, deserialize_with = "plain")]
    pub(super) y_labels: Vec<String>,
}

#[derive(Deserialize)]
pub(super) struct Bars {
    pub(super) label: String,
    #[serde(default, deserialize_with = "plain")]
    pub(super) color: String,
    #[serde(flatten)]
    pub(super) values: BTreeMap<String, Json>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct XyChart {
    #[serde(default, deserialize_with = "plain")]
    pub(super) label: String,
    #[serde(default, deserialize_with = "plain")]
    pub(super) x_label: String,
    #[serde(default, deserialize_with = "plain")]
    pub(super) y_label: String,
    #[serde(default, deserialize_with = "plain")]
    pub(super) x_unit: String,
    #[serde(default, deserialize_with = "plain")]
    pub(super) y_unit: String,
    pub(super) series: Vec<Series>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Series {
    #[serde(default, deserialize_with = "plain")]
    pub(super) label: String,
    pub(super) mode: String,
    #[serde(default, deserialize_with = "plain")]
    pub(super) color: String,
    #[serde(default)]
    pub(super) point_size: Option<PointSize>,
    pub(super) x: Vec<f64>,
    pub(super) y: Vec<f64>,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum PointSize {
    One(f64),
    Each(Vec<f64>),
}

#[derive(Deserialize)]
pub(super) struct RawFeature {
    #[serde(default, deserialize_with = "plain")]
    pub(super) label: String,
    pub(super) columns: Vec<String>,
    pub(super) data: Vec<Vec<f64>>,
}

#[derive(Deserialize)]
pub(super) struct Message {
    #[serde(default, deserialize_with = "plain")]
    pub(super) label: String,
    pub(super) data: MessageText,
}

#[derive(Deserialize)]
pub(super) struct MessageText {
    pub(super) title: String,
    pub(super) content: String,
    #[serde(default, deserialize_with = "plain")]
    pub(super) status: String,
}
