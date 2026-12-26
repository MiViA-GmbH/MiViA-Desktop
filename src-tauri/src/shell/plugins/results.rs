use std::collections::BTreeMap;

use mivia_plugin_sdk::v1::bin::X;
use mivia_plugin_sdk::v1::part::Part as Content;
use mivia_plugin_sdk::v1::remark::Level;
use mivia_plugin_sdk::v1::{
    Axis, BarChart, BarGroup, BarSet, Bin, Cell, Column, Histogram, LegendEntry, Line,
    MeasuredColumn, Measurements, Part, Picture, Range, Remark, Row, Table, Text, Value, Values,
    XyChart, cell, value,
};
use serde_json::Value as Json;

mod shown;
#[cfg(test)]
mod tests;

use shown::{Item, PointSize, Shown};

pub(super) fn parse(json: &str, labels: &BTreeMap<String, String>) -> Vec<Part> {
    let results: Vec<Json> = serde_json::from_str(json).unwrap_or_default();
    results
        .into_iter()
        .filter_map(|result| {
            let row = result.get("row").and_then(Json::as_u64);
            let shown: Shown = serde_json::from_value(result).ok()?;
            Some(Part {
                part: Some(Names(labels).content(shown)),
                row: row.and_then(|row| u32::try_from(row).ok()),
            })
        })
        .collect()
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

fn cell(json: &Json) -> Cell {
    Cell {
        cell: Some(
            json.as_f64()
                .map_or_else(|| cell::Cell::Text(text(json)), cell::Cell::Number),
        ),
    }
}

struct Names<'a>(&'a BTreeMap<String, String>);

impl Names<'_> {
    fn name(&self, key: &str) -> Option<Text> {
        let name = self.0.get(key).map_or(key, String::as_str);
        (!name.is_empty()).then(|| Text::new(name, name))
    }

    fn message(&self, key: &str) -> Option<Text> {
        let translated = self.0.get(&format!("message.{key}"));
        translated.map_or_else(|| self.name(key), |text| Some(Text::new(text, text)))
    }

    fn axis(&self, label: &str, unit: String) -> Axis {
        Axis {
            label: self.name(label),
            unit,
        }
    }

    fn content(&self, shown: Shown) -> Content {
        match shown {
            Shown::DataTable { data } => Content::Values(Values {
                values: data.into_iter().map(|item| self.value(item)).collect(),
            }),
            Shown::MultiColumnTable(table) => Content::Table(self.table(&table)),
            Shown::Image(image) => Content::Picture(self.picture(image)),
            Shown::Histogram(histogram) => Content::Histogram(self.histogram(histogram)),
            Shown::BarChart(chart) => Content::BarChart(self.bar_chart(&chart)),
            Shown::XyChart(chart) => Content::XyChart(self.xy_chart(chart)),
            Shown::RawFeature(raw) => Content::Measurements(self.measurements(raw)),
            Shown::Message(message) => Content::Remark(self.remark(&message)),
        }
    }

    fn value(&self, item: Item) -> Value {
        Value {
            label: self.name(&item.label),
            key: item.label,
            unit: item.unit,
            value: Some(item.value.as_f64().map_or_else(
                || value::Value::Text(text(&item.value)),
                value::Value::Number,
            )),
            hint: self.name(&item.label_tooltip),
            group: self.name(&item.group),
            color: item.color,
            ..Default::default()
        }
    }

    fn table(&self, table: &shown::Table) -> Table {
        let mut units = table.units.iter().cloned();
        let mut colors = table.row_colors.iter().cloned();
        let columns = table.headers.iter().map(|header| Column {
            label: self.name(header),
            unit: units.next().flatten().unwrap_or_default(),
        });
        let rows = table.data.iter().map(|row| Row {
            cells: row.iter().map(cell).collect(),
            color: colors.next().flatten().unwrap_or_default(),
        });
        Table {
            label: self.name(&table.label),
            columns: columns.collect(),
            rows: rows.collect(),
        }
    }

    fn picture(&self, image: shown::Image) -> Picture {
        let entry = |entry: &Json| {
            Some(LegendEntry {
                label: self.name(entry.get("label")?.as_str()?),
                color: entry.get("color")?.as_str()?.to_owned(),
            })
        };
        let legend = image.legend.as_array().into_iter().flatten();
        Picture {
            label: self.name(&image.label),
            staged_name: image.filename,
            legend: legend.filter_map(entry).collect(),
        }
    }

    fn histogram(&self, histogram: shown::Histogram) -> Histogram {
        let bin = |bin: shown::Bin| Bin {
            x: Some(match bin.x {
                shown::Position::Number(number) => X::Number(number),
                shown::Position::Text(text) => X::Text(text),
                shown::Position::Range(from, to) => X::Range(Range { from, to }),
            }),
            y: bin.y,
            color: bin.color,
        };
        Histogram {
            label: self.name(&histogram.label),
            x: Some(self.axis(&histogram.x_label, histogram.unit)),
            y: Some(self.axis(&histogram.y_label, String::new())),
            bins: histogram.data.into_iter().map(bin).collect(),
        }
    }

    fn bar_chart(&self, chart: &shown::BarChart) -> BarChart {
        let mut labels = chart.y_labels.iter();
        let sets = chart.keys.iter().map(|key| BarSet {
            key: key.clone(),
            label: self.name(labels.next().unwrap_or(key)),
        });
        let groups = chart.data.iter().map(|group| BarGroup {
            label: self.name(&group.label),
            color: group.color.clone(),
            values: chart
                .keys
                .iter()
                .map(|key| group.values.get(key).and_then(Json::as_f64))
                .map(Option::unwrap_or_default)
                .collect(),
        });
        BarChart {
            x: Some(self.axis(&chart.x_label, String::new())),
            sets: sets.collect(),
            groups: groups.collect(),
        }
    }

    fn xy_chart(&self, chart: shown::XyChart) -> XyChart {
        let line = |series: shown::Series| Line {
            label: self.name(&series.label),
            joined: series.mode.contains("line"),
            points: series.mode.contains("points"),
            color: series.color,
            point_sizes: match series.point_size {
                Some(PointSize::One(size)) => vec![size; series.x.len()],
                Some(PointSize::Each(sizes)) => sizes,
                None => Vec::new(),
            },
            x: series.x,
            y: series.y,
        };
        XyChart {
            label: self.name(&chart.label),
            x: Some(self.axis(&chart.x_label, chart.x_unit)),
            y: Some(self.axis(&chart.y_label, chart.y_unit)),
            lines: chart.series.into_iter().map(line).collect(),
        }
    }

    fn measurements(&self, raw: shown::RawFeature) -> Measurements {
        let columns = raw.columns.iter().zip(raw.data);
        Measurements {
            label: self.name(&raw.label),
            columns: columns
                .map(|(label, values)| MeasuredColumn {
                    label: self.name(label),
                    values,
                })
                .collect(),
        }
    }

    fn remark(&self, message: &shown::Message) -> Remark {
        let level = match message.data.status.as_str() {
            "warning" => Level::Warning,
            "error" => Level::Error,
            _ => Level::Info,
        };
        Remark {
            label: self.name(&message.label),
            title: self.message(&message.data.title),
            text: self.message(&message.data.content),
            level: level.into(),
        }
    }
}
