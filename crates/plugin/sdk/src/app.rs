use tonic::transport::Channel;
use tonic::{Code, Status};

use crate::link::{MAX_MESSAGE_BYTES, is_lost};
use crate::v1;
use crate::v1::app_client::AppClient;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AppError {
    #[error("the app is gone")]
    Gone,
    #[error("{0}")]
    NotAllowed(String),
    #[error("{0}")]
    Offline(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Refused(String),
}

impl From<Status> for AppError {
    fn from(status: Status) -> Self {
        let message = status.message().to_owned();
        let code = status.code();
        if is_lost(&status) {
            Self::Gone
        } else if code == Code::PermissionDenied {
            Self::NotAllowed(message)
        } else if code == Code::Unavailable {
            Self::Offline(message)
        } else if code == Code::NotFound {
            Self::NotFound(message)
        } else {
            Self::Refused(message)
        }
    }
}

#[derive(Clone, Debug)]
pub struct App {
    client: AppClient<Channel>,
}

macro_rules! calls {
    ($($name:ident($request:ident) -> $response:ident),+ $(,)?) => {
        impl App {
            $(pub async fn $name(&self, request: v1::$request) -> Result<v1::$response, AppError> {
                Ok(self.client.clone().$name(request).await?.into_inner())
            })+
        }
    };
}

calls! {
    get_app(GetAppRequest) -> GetAppResponse,
    get_account(GetAccountRequest) -> GetAccountResponse,
    list_folders(ListFoldersRequest) -> ListFoldersResponse,
    list_models(ListModelsRequest) -> ListModelsResponse,
    list_series(ListSeriesRequest) -> ListSeriesResponse,
    get_series(GetSeriesRequest) -> GetSeriesResponse,
    get_results(GetResultsRequest) -> GetResultsResponse,
    copy_image(CopyImageRequest) -> CopyImageResponse,
    copy_report(CopyReportRequest) -> CopyReportResponse,
    save_image(SaveImageRequest) -> SaveImageResponse,
    finish_series(FinishSeriesRequest) -> FinishSeriesResponse,
    create_report(CreateReportRequest) -> CreateReportResponse,
    pause_folder(PauseFolderRequest) -> PauseFolderResponse,
    resume_folder(ResumeFolderRequest) -> ResumeFolderResponse,
    notify(NotifyRequest) -> NotifyResponse,
    open(OpenRequest) -> OpenResponse,
    get_settings(GetSettingsRequest) -> GetSettingsResponse,
    get_secret(GetSecretRequest) -> GetSecretResponse,
    save_settings(SaveSettingsRequest) -> SaveSettingsResponse,
    send_to_window(SendToWindowRequest) -> SendToWindowResponse,
    save_result(SaveResultRequest) -> SaveResultResponse,
    remove_result(RemoveResultRequest) -> RemoveResultResponse,
    set_status(SetStatusRequest) -> SetStatusResponse,
    add_source_image(AddSourceImageRequest) -> AddSourceImageResponse,
    finish_source_series(FinishSourceSeriesRequest) -> FinishSourceSeriesResponse,
}

impl App {
    pub(crate) fn new(channel: Channel) -> Self {
        Self {
            client: AppClient::new(channel).max_decoding_message_size(MAX_MESSAGE_BYTES),
        }
    }
}
