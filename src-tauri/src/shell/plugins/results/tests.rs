use mivia_plugin_sdk::v1::Text;

use super::{BTreeMap, Content, Level, Part, X, cell, parse, value};

const MOCK: &str = include_str!("../../../../../ui/src/app/mock/preview-results.json");

fn named(text: &str) -> Text {
    Text::new(text, text)
}

fn read(json: &str) -> Vec<Content> {
    let labels = BTreeMap::from([
        ("FERRITE".to_owned(), "Ferrite".to_owned()),
        (
            "message.low_quality".to_owned(),
            "Low image quality".to_owned(),
        ),
    ]);
    let parts = parse(json, &labels).into_iter();
    parts.filter_map(|part| part.part).collect()
}

#[test]
fn values_tables_and_pictures_are_read_in_their_order() {
    let parts = read(
        r#"[
            {"type":"image","label":"FERRITE","filename":"r.png",
             "legend":[{"label":"FERRITE","color":"blue"},{"label":"x"}]},
            {"type":"data-table","data":[
                {"label":"FERRITE","unit":"%","value":69.5,"group":null},
                {"label":"GRADE","value":"A"}]},
            {"type":"multi-column-table","label":"FERRITE","headers":["a","b"],
             "unit":["um",null],"data":[[1,null],["x",2.5]]},
            {"type":"image"},
            {"type":"new-kind"}
        ]"#,
    );
    let [
        Content::Picture(picture),
        Content::Values(values),
        Content::Table(table),
    ] = parts.as_slice()
    else {
        panic!("{parts:?}");
    };
    assert_eq!(
        (&picture.label, picture.legend.len()),
        (&Some(named("Ferrite")), 1)
    );
    let [ferrite, grade] = values.values.as_slice() else {
        panic!("{values:?}");
    };
    assert_eq!(
        (ferrite.key.as_str(), &ferrite.label),
        ("FERRITE", &Some(named("Ferrite")))
    );
    assert_eq!(ferrite.value, Some(value::Value::Number(69.5)));
    assert_eq!(grade.value, Some(value::Value::Text("A".to_owned())));
    assert_eq!(table.columns[0].unit, "um");
    assert_eq!(table.rows[0].cells[0].cell, Some(cell::Cell::Number(1.0)));
    assert_eq!(
        table.rows[0].cells[1].cell,
        Some(cell::Cell::Text(String::new()))
    );
    assert_eq!(read("not json"), []);
}

#[test]
fn charts_and_messages_are_read() {
    let parts = read(
        r#"[
            {"type":"histogram","unit":"um","data":[
                {"x":[1,2],"y":3},{"x":"<1","y":4,"color":"black"},{"x":5,"y":6}]},
            {"type":"bar-chart","keys":["FERRITE","b"],"data":[{"label":"s","color":"red","b":2}]},
            {"type":"xy-chart","label":"l","xLabel":"x","yLabel":"y","series":[
                {"label":"a","mode":"line+points","pointSize":3,"x":[1,2],"y":[3,4]}]},
            {"type":"message","data":{"title":"low_quality","content":"c","status":"warning"}}
        ]"#,
    );
    let [
        Content::Histogram(histogram),
        Content::BarChart(bars),
        Content::XyChart(xy),
        Content::Remark(remark),
    ] = parts.as_slice()
    else {
        panic!("{parts:?}");
    };
    assert!(matches!(histogram.bins[0].x, Some(X::Range(range)) if range.to > 1.9));
    assert_eq!(bars.sets[0].label, Some(named("Ferrite")));
    assert_eq!(bars.groups[0].values, [0.0, 2.0]);
    assert!(xy.lines[0].joined && xy.lines[0].points);
    assert_eq!(xy.lines[0].point_sizes, [3.0, 3.0]);
    assert_eq!(
        (&remark.title, &remark.text, remark.level()),
        (
            &Some(named("Low image quality")),
            &Some(named("c")),
            Level::Warning
        )
    );
}

#[test]
fn only_broken_results_are_left_out() {
    let all: Vec<serde_json::Value> = serde_json::from_str(MOCK).unwrap();
    let has_content = |result: &&serde_json::Value| {
        ["data", "filename", "series"]
            .iter()
            .any(|key| result.get(key).is_some())
    };
    let whole = all.iter().filter(has_content).count();
    assert_eq!(whole, all.len() - 2);
    assert_eq!(parse(MOCK, &BTreeMap::new()).len(), whole);
}

#[test]
fn the_row_of_a_result_is_kept() {
    let json =
        r#"[{"type":"image","filename":"a.png","row":2},{"type":"image","filename":"b.png"}]"#;
    let rows: Vec<Option<u32>> = parse(json, &BTreeMap::new())
        .into_iter()
        .map(|part: Part| part.row)
        .collect();
    assert_eq!(rows, [Some(2), None]);
}
