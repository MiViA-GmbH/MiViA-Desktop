use mivia_application::errors::{not_found, pipeline_error};
use mivia_application::pipeline::{Original, PreviewSubject, SavedCheck};
use mivia_domain::ids::{ReportPartId, SourceFileId};
use mivia_plugin_host::Status;
use mivia_plugin_sdk::v1::{
    CopyImageRequest, CopyImageResponse, CopyReportRequest, CopyReportResponse, NamedFile,
};

use super::app::{PluginApp, on_disk};
use super::convert::{SITE, missing, refused, split_image};
use super::files;
use crate::shell::cx::parse_id;

pub(super) async fn copy_image(
    plugin: &PluginApp,
    request: CopyImageRequest,
) -> Result<CopyImageResponse, Status> {
    let (_, item) = split_image(&request.image_id)?;
    let id = SourceFileId(parse_id(item, SITE).map_err(refused)?);
    let ready = plugin.cx().ready().await;
    let pipeline = ready.pipeline().map_err(refused)?;
    let original = pipeline.original(PreviewSubject::Source(id)).await;
    let original = original.map_err(|error| refused(pipeline_error(&error, SITE)))?;
    let Original::Source(path) = original else {
        return Err(missing("image"));
    };
    let file_name = path.file_name().unwrap_or_default().to_owned();
    let extension = file_name
        .rsplit_once('.')
        .map_or("", |(_, extension)| extension);
    let staged_name = format!("image-{}.{}", id.0, extension.to_ascii_lowercase());
    let target = files::staged(&plugin.inbox, &staged_name)?;
    on_disk(move || std::fs::copy(path.to_string(), target)).await?;
    Ok(CopyImageResponse {
        image: Some(NamedFile {
            staged_name,
            file_name,
        }),
    })
}

pub(super) async fn copy_report(
    plugin: &PluginApp,
    request: CopyReportRequest,
) -> Result<CopyReportResponse, Status> {
    let id = parse_id(&request.report_id, SITE).map_err(refused)?;
    let ready = plugin.cx().ready().await;
    let pipeline = ready.pipeline().map_err(refused)?;
    let check = pipeline.check_saved_report(ReportPartId(id)).await;
    let path = match check.map_err(|error| refused(pipeline_error(&error, SITE)))? {
        SavedCheck::Intact(path) => path.to_string(),
        SavedCheck::Changed(_) => return Err(refused(not_found("reportChanged", SITE))),
        SavedCheck::Missing(_) => return Err(refused(not_found("reportMissing", SITE))),
    };
    let extension = path
        .rsplit_once('.')
        .map_or("pdf", |(_, extension)| extension);
    let staged_name = format!("report-{id}.{}", extension.to_ascii_lowercase());
    let target = files::staged(&plugin.inbox, &staged_name)?;
    on_disk(move || std::fs::copy(path, target)).await?;
    Ok(CopyReportResponse { staged_name })
}
