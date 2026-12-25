use std::sync::Arc;

use mivia_plugin_sdk::v1::app_server::App;
use mivia_plugin_sdk::v1::{
    Folder, ListFoldersRequest, ListFoldersResponse, SaveImageRequest, SaveImageResponse,
};
use mivia_ports::plugin::{PluginApp, SaveImage};
use tonic::{Request, Response, Status};

pub(crate) struct AppService(pub(crate) Arc<dyn PluginApp>);

#[tonic::async_trait]
impl App for AppService {
    async fn list_folders(
        &self,
        _: Request<ListFoldersRequest>,
    ) -> Result<Response<ListFoldersResponse>, Status> {
        let folders = self.0.folders().await.map_err(refused)?.into_iter();
        Ok(Response::new(ListFoldersResponse {
            folders: folders
                .map(|folder| Folder {
                    id: folder.id,
                    name: folder.name,
                })
                .collect(),
        }))
    }

    async fn save_image(
        &self,
        request: Request<SaveImageRequest>,
    ) -> Result<Response<SaveImageResponse>, Status> {
        let request = request.into_inner();
        let image = SaveImage {
            folder_id: request.folder_id,
            staged_name: request.staged_name,
            file_name: request.file_name,
        };
        let file_name = self.0.save_image(image).await.map_err(refused)?;
        Ok(Response::new(SaveImageResponse { file_name }))
    }
}

fn refused(message: String) -> Status {
    Status::failed_precondition(message)
}
