use mivia_plugin_sdk::v1::value::Value;
use mivia_plugin_sdk::v1::{GetResultsRequest, GetSeriesRequest, Result as Computed};
use mivia_plugin_sdk::{CallError, Session};

use crate::plugin::failed;

pub(crate) async fn series(session: &Session, series_id: &str) -> Result<(), CallError> {
    let request = GetSeriesRequest {
        series_id: series_id.to_owned(),
    };
    let series = session.app.get_series(request).await.map_err(failed)?;
    let mut table = String::from("image;value;unit;result\n");
    for image in series.images {
        let request = GetResultsRequest { image_id: image.id };
        let results = session.app.get_results(request).await.map_err(failed)?;
        for value in results.results.iter().flat_map(Computed::values) {
            let cells = [
                &image.file_name,
                &value.label,
                &value.unit,
                &text(value.value.as_ref()),
            ];
            table.push_str(&cells.map(|cell| quoted(cell)).join(";"));
            table.push('\n');
        }
    }
    std::fs::create_dir_all(&session.data_dir).map_err(failed)?;
    let file = session.data_dir.join("last-export.csv");
    std::fs::write(file, table).map_err(failed)
}

fn text(value: Option<&Value>) -> String {
    match value {
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Text(text)) => text.clone(),
        None => String::new(),
    }
}

fn quoted(cell: &str) -> String {
    format!("\"{}\"", cell.replace('"', "\"\""))
}
