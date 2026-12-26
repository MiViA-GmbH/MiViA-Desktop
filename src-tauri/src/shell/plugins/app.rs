use super::convert::unread;
use super::{act, copy, read};
use crate::shell::cx::Cx;
use mivia_plugin_host::{AppApi, Request, Response, Status, async_trait};
use mivia_plugin_sdk::v1::{
    CopyImageRequest, CopyImageResponse, CopyReportRequest, CopyReportResponse,
    CreateReportRequest, CreateReportResponse, FinishSeriesRequest, FinishSeriesResponse,
    GetAccountRequest, GetAccountResponse, GetAppRequest, GetAppResponse, GetResultsRequest,
    GetResultsResponse, GetSeriesRequest, GetSeriesResponse, ListFoldersRequest,
    ListFoldersResponse, ListModelsRequest, ListModelsResponse, ListSeriesRequest,
    ListSeriesResponse, NotifyRequest, NotifyResponse, OpenRequest, OpenResponse,
    PauseFolderRequest, PauseFolderResponse, ResumeFolderRequest, ResumeFolderResponse,
    SaveImageRequest, SaveImageResponse, SendToWindowRequest, SendToWindowResponse,
};
use mivia_ports::ipc::views::FolderView;
use mivia_ports::queries::Queries;
use std::io;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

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

#[async_trait]
impl AppApi for PluginApp {
    async fn get_app(
        &self,
        request: Request<GetAppRequest>,
    ) -> Result<Response<GetAppResponse>, Status> {
        read::get_app(self, request.into_inner())
            .await
            .map(Response::new)
    }

    async fn get_account(
        &self,
        request: Request<GetAccountRequest>,
    ) -> Result<Response<GetAccountResponse>, Status> {
        read::get_account(self, request.into_inner())
            .await
            .map(Response::new)
    }

    async fn list_folders(
        &self,
        request: Request<ListFoldersRequest>,
    ) -> Result<Response<ListFoldersResponse>, Status> {
        read::list_folders(self, request.into_inner())
            .await
            .map(Response::new)
    }

    async fn list_models(
        &self,
        request: Request<ListModelsRequest>,
    ) -> Result<Response<ListModelsResponse>, Status> {
        read::list_models(self, request.into_inner())
            .await
            .map(Response::new)
    }

    async fn list_series(
        &self,
        request: Request<ListSeriesRequest>,
    ) -> Result<Response<ListSeriesResponse>, Status> {
        read::list_series(self, request.into_inner())
            .await
            .map(Response::new)
    }

    async fn get_series(
        &self,
        request: Request<GetSeriesRequest>,
    ) -> Result<Response<GetSeriesResponse>, Status> {
        read::get_series(self, request.into_inner())
            .await
            .map(Response::new)
    }

    async fn get_results(
        &self,
        request: Request<GetResultsRequest>,
    ) -> Result<Response<GetResultsResponse>, Status> {
        read::get_results(self, request.into_inner())
            .await
            .map(Response::new)
    }

    async fn copy_image(
        &self,
        request: Request<CopyImageRequest>,
    ) -> Result<Response<CopyImageResponse>, Status> {
        copy::copy_image(self, request.into_inner())
            .await
            .map(Response::new)
    }

    async fn copy_report(
        &self,
        request: Request<CopyReportRequest>,
    ) -> Result<Response<CopyReportResponse>, Status> {
        copy::copy_report(self, request.into_inner())
            .await
            .map(Response::new)
    }

    async fn save_image(
        &self,
        request: Request<SaveImageRequest>,
    ) -> Result<Response<SaveImageResponse>, Status> {
        act::save_image(self, request.into_inner())
            .await
            .map(Response::new)
    }

    async fn finish_series(
        &self,
        request: Request<FinishSeriesRequest>,
    ) -> Result<Response<FinishSeriesResponse>, Status> {
        act::finish_series(self, request.into_inner())
            .await
            .map(Response::new)
    }

    async fn create_report(
        &self,
        request: Request<CreateReportRequest>,
    ) -> Result<Response<CreateReportResponse>, Status> {
        act::create_report(self, request.into_inner())
            .await
            .map(Response::new)
    }

    async fn pause_folder(
        &self,
        request: Request<PauseFolderRequest>,
    ) -> Result<Response<PauseFolderResponse>, Status> {
        act::pause_folder(self, request.into_inner())
            .await
            .map(Response::new)
    }

    async fn resume_folder(
        &self,
        request: Request<ResumeFolderRequest>,
    ) -> Result<Response<ResumeFolderResponse>, Status> {
        act::resume_folder(self, request.into_inner())
            .await
            .map(Response::new)
    }

    async fn notify(
        &self,
        request: Request<NotifyRequest>,
    ) -> Result<Response<NotifyResponse>, Status> {
        act::notify(self, request.into_inner())
            .await
            .map(Response::new)
    }

    async fn open(&self, request: Request<OpenRequest>) -> Result<Response<OpenResponse>, Status> {
        act::open(self, request.into_inner())
            .await
            .map(Response::new)
    }

    async fn send_to_window(
        &self,
        request: Request<SendToWindowRequest>,
    ) -> Result<Response<SendToWindowResponse>, Status> {
        act::send_to_window(self, &request.into_inner()).map(Response::new)
    }
}
