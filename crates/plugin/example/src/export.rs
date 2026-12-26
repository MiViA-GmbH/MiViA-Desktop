use mivia_plugin_sdk::v1::value::Value;
use mivia_plugin_sdk::v1::{GetResultsRequest, GetSeriesRequest, ImageResult};
use mivia_plugin_sdk::{AppError, CallError, Session};

pub(crate) async fn series(session: &Session, series_id: &str) -> Result<(), CallError> {
    let request = GetSeriesRequest {
        series_id: series_id.to_owned(),
    };
    let series = session.app.get_series(request).await?;
    let language = &session.language;
    let mut table = String::from("image;value;unit;result\n");
    for image in series.images {
        let request = GetResultsRequest {
            image_id: image.id,
            with_pictures: false,
        };
        let results = match session.app.get_results(request).await {
            Err(AppError::NotFound(_)) => continue,
            results => results?,
        };
        for value in results.results.iter().flat_map(ImageResult::values) {
            let label = value
                .label
                .as_ref()
                .map_or("", |label| label.shown(language));
            let cells = [
                image.file_name.as_str(),
                label,
                value.unit.as_str(),
                &text(value.value.as_ref()),
            ];
            table.push_str(&cells.map(quoted).join(";"));
            table.push('\n');
        }
    }
    std::fs::create_dir_all(&session.data_dir)?;
    let file = session.data_dir.join("last-export.csv");
    Ok(std::fs::write(file, table)?)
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
