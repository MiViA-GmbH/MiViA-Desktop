use std::future::{Future, ready};

use serde_json::Value;
use tonic::{Request, Response, Status};

use crate::serve::CallError;
use crate::v1;
use crate::v1::plugin_server::Plugin as PluginService;
use crate::v1::{
    CallRequest, CallResponse, Event, HandleEventResponse, RunCommandRequest, RunCommandResponse,
    Target,
};

pub(crate) struct Service<P>(pub(crate) P);

macro_rules! plugin {
    ($($name:ident($request:ident) -> $response:ident),+ $(,)?) => {
        pub trait Plugin: Send + Sync + 'static {
            fn call(
                &self,
                _method: &str,
                _payload: Value,
            ) -> impl Future<Output = Result<Value, CallError>> + Send {
                ready(Err(CallError::UnknownMethod))
            }

            fn event(&self, _event: Event) -> impl Future<Output = Result<(), CallError>> + Send {
                ready(Ok(()))
            }

            fn command(
                &self,
                _command: &str,
                _target: Target,
            ) -> impl Future<Output = Result<RunCommandResponse, CallError>> + Send {
                ready(Err(CallError::UnknownMethod))
            }

            $(fn $name(
                &self,
                _request: v1::$request,
            ) -> impl Future<Output = Result<v1::$response, CallError>> + Send {
                ready(Err(CallError::UnknownMethod))
            })+
        }

        #[tonic::async_trait]
        impl<P: Plugin> PluginService for Service<P> {
            async fn call(
                &self,
                request: Request<CallRequest>,
            ) -> Result<Response<CallResponse>, Status> {
                let request = request.into_inner();
                let payload = serde_json::from_str(&request.payload_json)
                    .map_err(|error| Status::invalid_argument(error.to_string()))?;
                let answer = self.0.call(&request.method, payload).await?;
                Ok(Response::new(CallResponse {
                    payload_json: answer.to_string(),
                }))
            }

            async fn handle_event(
                &self,
                request: Request<Event>,
            ) -> Result<Response<HandleEventResponse>, Status> {
                self.0.event(request.into_inner()).await?;
                Ok(Response::new(HandleEventResponse {}))
            }

            async fn run_command(
                &self,
                request: Request<RunCommandRequest>,
            ) -> Result<Response<RunCommandResponse>, Status> {
                let request = request.into_inner();
                let target = request.target.unwrap_or_default();
                let answer = self.0.command(&request.command, target).await?;
                Ok(Response::new(answer))
            }

            $(async fn $name(
                &self,
                request: Request<v1::$request>,
            ) -> Result<Response<v1::$response>, Status> {
                Ok(Response::new(self.0.$name(request.into_inner()).await?))
            })+
        }
    };
}

plugin! {
    check_settings(CheckSettingsRequest) -> CheckSettingsResponse,
    start_source(StartSourceRequest) -> StartSourceResponse,
    stop_source(StopSourceRequest) -> StopSourceResponse,
    convert_image(ConvertImageRequest) -> ConvertImageResponse,
    check_image(CheckImageRequest) -> CheckImageResponse,
    describe_image(DescribeImageRequest) -> DescribeImageResponse,
    get_compute_state(GetComputeStateRequest) -> GetComputeStateResponse,
    list_compute_models(ListComputeModelsRequest) -> ListComputeModelsResponse,
    start_job(StartJobRequest) -> StartJobResponse,
    get_jobs(GetJobsRequest) -> GetJobsResponse,
    get_job_result(GetJobResultRequest) -> GetJobResultResponse,
    end_job(EndJobRequest) -> EndJobResponse,
    extend_result(ExtendResultRequest) -> ExtendResultResponse,
    build_report(BuildReportRequest) -> BuildReportResponse,
    export_series(ExportSeriesRequest) -> ExportSeriesResponse,
    get_details(GetDetailsRequest) -> GetDetailsResponse,
}
