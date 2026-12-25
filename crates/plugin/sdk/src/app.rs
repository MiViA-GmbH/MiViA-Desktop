use tonic::transport::Channel;
use tonic::{Code, Status};

use crate::v1::app_client::AppClient;
use crate::v1::{ListFoldersRequest, SaveImageRequest};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AppError {
    #[error("the app is gone")]
    Gone,
    #[error("{0}")]
    Refused(String),
}

impl From<Status> for AppError {
    fn from(status: Status) -> Self {
        if status.code() == Code::Unavailable {
            return Self::Gone;
        }
        Self::Refused(status.message().to_owned())
    }
}

#[derive(Clone, Debug)]
pub struct App {
    client: AppClient<Channel>,
}

impl App {
    pub(crate) fn new(channel: Channel) -> Self {
        Self {
            client: AppClient::new(channel),
        }
    }

    pub async fn folders(&self) -> Result<Vec<Folder>, AppError> {
        let answer = self
            .client
            .clone()
            .list_folders(ListFoldersRequest {})
            .await?;
        let folders = answer.into_inner().folders.into_iter();
        Ok(folders
            .map(|folder| Folder {
                id: folder.id,
                name: folder.name,
            })
            .collect())
    }

    pub async fn save_image(
        &self,
        folder_id: &str,
        staged_name: &str,
        file_name: &str,
    ) -> Result<String, AppError> {
        let request = SaveImageRequest {
            folder_id: folder_id.to_owned(),
            staged_name: staged_name.to_owned(),
            file_name: file_name.to_owned(),
        };
        let answer = self.client.clone().save_image(request).await?;
        Ok(answer.into_inner().file_name)
    }
}
