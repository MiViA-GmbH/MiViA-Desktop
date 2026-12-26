use super::app::{PluginApp, on_disk};
use super::convert::{capped, missing, refused, split_image};
use super::files;
use super::window as own_window;
use crate::shell::events::Route;
use crate::shell::{history, open, series_actions, setup, window};
use mivia_domain::path::WinPath;
use mivia_os::Toast;
use mivia_plugin_host::Status;
use mivia_plugin_sdk::v1::target::Target as On;
use mivia_plugin_sdk::v1::{
    CreateReportRequest, CreateReportResponse, FinishSeriesRequest, FinishSeriesResponse,
    NotifyRequest, NotifyResponse, OpenRequest, OpenResponse, OwnPlace, PauseFolderRequest,
    PauseFolderResponse, ReportFormat, ResumeFolderRequest, ResumeFolderResponse, SaveImageRequest,
    SaveImageResponse, SendToWindowRequest, SendToWindowResponse, Target, Text,
};
use mivia_ports::ipc::history::{CustomReportInput, ReportOrder};
use mivia_ports::ipc::screens::{Language, OpenTarget};

pub(super) async fn save_image(
    plugin: &PluginApp,
    request: SaveImageRequest,
) -> Result<SaveImageResponse, Status> {
    let from = files::staged(&plugin.outbox, &request.staged_name)?;
    let folders = plugin.folder_views().await?.into_iter();
    let folder = folders
        .filter(|folder| !folder.missing && folder.waiting_since.is_none())
        .find(|folder| folder.id == request.folder_id)
        .ok_or_else(|| missing("folder"))?;
    let folder = WinPath::parse(&folder.path).map_err(|_| missing("folder"))?;
    let saved = on_disk(move || files::save_image(&from, &folder, &request.file_name));
    Ok(SaveImageResponse {
        file_name: saved.await?,
    })
}

pub(super) async fn finish_series(
    plugin: &PluginApp,
    request: FinishSeriesRequest,
) -> Result<FinishSeriesResponse, Status> {
    let id = request.series_id;
    let finished = series_actions::finish_series(&plugin.cx(), &id).await;
    finished.map_err(refused)?;
    Ok(FinishSeriesResponse {})
}

pub(super) async fn create_report(
    plugin: &PluginApp,
    request: CreateReportRequest,
) -> Result<CreateReportResponse, Status> {
    let ready = plugin.cx().ready().await;
    let language: Language = setup::language(&ready).await.into();
    let formats = request.formats().filter_map(|format| match format {
        ReportFormat::Pdf => Some("pdf".to_owned()),
        ReportFormat::Csv => Some("csv".to_owned()),
        ReportFormat::Unspecified => None,
    });
    let input = CustomReportInput {
        formats: formats.collect(),
        series: request.series_ids,
        name: request.name,
        language,
        decimal_comma: language == Language::De,
        include_images: true,
        order: ReportOrder::Name,
        folder_pick: None,
    };
    let created = history::create(&plugin.cx(), input).await;
    created.map_err(refused)?;
    Ok(CreateReportResponse {})
}

pub(super) async fn pause_folder(
    plugin: &PluginApp,
    request: PauseFolderRequest,
) -> Result<PauseFolderResponse, Status> {
    let id = request.folder_id;
    let paused = series_actions::pause_folder(&plugin.cx(), &id).await;
    paused.map_err(refused)?;
    Ok(PauseFolderResponse {})
}

pub(super) async fn resume_folder(
    plugin: &PluginApp,
    request: ResumeFolderRequest,
) -> Result<ResumeFolderResponse, Status> {
    let id = request.folder_id;
    let resumed = series_actions::resume_folder(&plugin.cx(), &id).await;
    resumed.map_err(refused)?;
    Ok(ResumeFolderResponse {})
}

pub(super) async fn notify(
    plugin: &PluginApp,
    request: NotifyRequest,
) -> Result<NotifyResponse, Status> {
    let tag = format!("plugin-{}", plugin.id);
    let language = super::language(&plugin.app).await;
    let shown = |text: Option<Text>| capped(text.unwrap_or_default().shown(language));
    let (title, text) = (shown(request.title), shown(request.text));
    let clicked = plugin.clone();
    let shown = on_disk(move || {
        let toast = Toast {
            tag: &tag,
            title: &title,
            body: Some(&text),
            button: None,
        };
        mivia_os::show_toast(&toast, move || {
            open_later(&clicked, request.target.as_ref());
        })
    });
    Ok(NotifyResponse {
        shown: shown.await?,
    })
}

fn open_later(plugin: &PluginApp, target: Option<&Target>) {
    let Some(target) = target.cloned() else {
        return;
    };
    let plugin = plugin.clone();
    tauri::async_runtime::spawn(async move {
        let request = OpenRequest {
            target: Some(target),
        };
        if let Err(error) = open(&plugin, request).await {
            tracing::warn!(plugin = %plugin.id, %error, "plugin.notOpened");
        }
    });
}

pub(super) async fn open(plugin: &PluginApp, request: OpenRequest) -> Result<OpenResponse, Status> {
    let route = match request.target.and_then(|target| target.target) {
        Some(On::FolderId(id)) => Route::Folder { id },
        Some(On::SeriesId(id)) => Route::Series { id },
        Some(On::ImageId(id)) => {
            let (series, item) = split_image(&id)?;
            Route::Image {
                series_id: series.to_owned(),
                item_id: item.to_owned(),
            }
        }
        Some(On::ReportId(part_id)) => {
            let ready = plugin.cx().ready().await;
            let opened = open::target(&ready, OpenTarget::Report { part_id }).await;
            opened.map_err(refused)?;
            return Ok(OpenResponse {});
        }
        Some(On::Own(place)) if place == i32::from(OwnPlace::Window) => {
            let opened = own_window::show(&plugin.app, &plugin.id);
            opened.map_err(|error| Status::failed_precondition(error.to_string()))?;
            return Ok(OpenResponse {});
        }
        Some(On::Own(_)) => Route::Plugins,
        None => return Err(Status::invalid_argument("nothing to open")),
    };
    window::open_at(&plugin.app, route);
    Ok(OpenResponse {})
}

pub(super) fn send_to_window(
    plugin: &PluginApp,
    request: &SendToWindowRequest,
) -> Result<SendToWindowResponse, Status> {
    let payload: serde_json::Value = serde_json::from_str(&request.payload_json)
        .map_err(|error| Status::invalid_argument(error.to_string()))?;
    own_window::send(&plugin.app, &plugin.id, &request.name, &payload)
        .map_err(|error| Status::internal(error.to_string()))?;
    Ok(SendToWindowResponse {})
}
