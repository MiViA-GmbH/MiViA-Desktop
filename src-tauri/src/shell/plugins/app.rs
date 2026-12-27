use super::convert::unread;
use super::{act, copy, own, read};
use crate::shell::cx::Cx;
use mivia_plugin_host::{AppApi, Request, Response, Status, async_trait};
use mivia_plugin_sdk::v1;
use mivia_ports::ipc::views::FolderView;
use mivia_ports::queries::Queries;
use std::io;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

#[derive(Clone)]
pub(super) struct PluginApp {
    pub(super) app: AppHandle,
    pub(super) id: String,
    pub(super) inbox: PathBuf,
    pub(super) outbox: PathBuf,
}

pub(super) async fn on_disk<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> Result<T, Status> {
    let done = tokio::task::spawn_blocking(work).await;
    let done = done.map_err(|error| Status::internal(error.to_string()))?;
    done.map_err(|error| Status::failed_precondition(error.to_string()))
}

impl PluginApp {
    pub(super) fn new(app: AppHandle, id: String, own: &Path) -> Self {
        Self {
            app,
            id,
            inbox: own.join("inbox"),
            outbox: own.join("outbox"),
        }
    }

    pub(super) fn cx(&self) -> tauri::State<'_, Cx> {
        self.app.state::<Cx>()
    }

    pub(super) async fn folder_views(&self) -> Result<Vec<FolderView>, Status> {
        let ready = self.cx().ready().await;
        let found = ready.store.list_folders(ready.scope).await;
        found
            .map(|view| view.folders)
            .map_err(|error| unread(&error))
    }
}

macro_rules! app_calls {
    ($($module:ident::$name:ident($request:ident) -> $response:ident),+ $(,)?) => {
        #[async_trait]
        impl AppApi for PluginApp {
            async fn send_to_window(
                &self,
                request: Request<v1::SendToWindowRequest>,
            ) -> Result<Response<v1::SendToWindowResponse>, Status> {
                act::send_to_window(self, &request.into_inner()).map(Response::new)
            }

            async fn set_status(
                &self,
                request: Request<v1::SetStatusRequest>,
            ) -> Result<Response<v1::SetStatusResponse>, Status> {
                Ok(Response::new(own::set_status(self, request.into_inner())))
            }

            $(async fn $name(
                &self,
                request: Request<v1::$request>,
            ) -> Result<Response<v1::$response>, Status> {
                $module::$name(self, request.into_inner()).await.map(Response::new)
            })+
        }
    };
}

app_calls! {
    read::get_app(GetAppRequest) -> GetAppResponse,
    read::get_account(GetAccountRequest) -> GetAccountResponse,
    read::list_folders(ListFoldersRequest) -> ListFoldersResponse,
    read::list_models(ListModelsRequest) -> ListModelsResponse,
    read::list_series(ListSeriesRequest) -> ListSeriesResponse,
    read::get_series(GetSeriesRequest) -> GetSeriesResponse,
    read::get_results(GetResultsRequest) -> GetResultsResponse,
    copy::copy_image(CopyImageRequest) -> CopyImageResponse,
    copy::copy_report(CopyReportRequest) -> CopyReportResponse,
    act::save_image(SaveImageRequest) -> SaveImageResponse,
    act::finish_series(FinishSeriesRequest) -> FinishSeriesResponse,
    act::create_report(CreateReportRequest) -> CreateReportResponse,
    act::pause_folder(PauseFolderRequest) -> PauseFolderResponse,
    act::resume_folder(ResumeFolderRequest) -> ResumeFolderResponse,
    act::notify(NotifyRequest) -> NotifyResponse,
    act::open(OpenRequest) -> OpenResponse,
    own::get_settings(GetSettingsRequest) -> GetSettingsResponse,
    own::get_secret(GetSecretRequest) -> GetSecretResponse,
    own::save_settings(SaveSettingsRequest) -> SaveSettingsResponse,
    own::add_source_image(AddSourceImageRequest) -> AddSourceImageResponse,
    own::finish_source_series(FinishSourceSeriesRequest) -> FinishSourceSeriesResponse,
}
