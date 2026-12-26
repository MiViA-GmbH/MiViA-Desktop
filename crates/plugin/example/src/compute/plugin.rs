use std::future::{Future, ready};

use mivia_plugin_sdk::v1::{
    BuildReportRequest, BuildReportResponse, ComputeModel, EndJobRequest, EndJobResponse,
    GetComputeStateRequest, GetComputeStateResponse, GetJobResultRequest, GetJobResultResponse,
    GetJobsRequest, GetJobsResponse, GetResultsRequest, GetSecretRequest, GetSeriesRequest, Job,
    JobState, ListComputeModelsRequest, ListComputeModelsResponse, NamedFile, Problem, ProblemKind,
    StartJobRequest, StartJobResponse, Text,
};
use mivia_plugin_sdk::{CallError, Plugin, Session};

use crate::jobs::{Jobs, MODEL_VERSION};

const MODEL: &str = "brightness";
const LICENSE: &str = "license";

pub(crate) struct Compute {
    session: Session,
    jobs: Jobs,
}

impl Compute {
    pub(crate) fn new(session: Session) -> Self {
        Self {
            jobs: Jobs::new(&session.data_dir),
            session,
        }
    }

    async fn problem(&self) -> Result<Option<Problem>, CallError> {
        let license = GetSecretRequest {
            name: LICENSE.to_owned(),
        };
        let license = self.session.app.get_secret(license).await?;
        let text = Text::new(
            "Enter the license key.",
            "Geben Sie den Lizenzschlüssel ein.",
        );
        let missing = license.secret.is_none();
        Ok(missing.then(|| Problem::new(ProblemKind::License, text)))
    }

    fn on_list_compute_models() -> ListComputeModelsResponse {
        let model = ComputeModel {
            id: MODEL.to_owned(),
            name: Some(Text::new("Brightness", "Helligkeit")),
            description: Some("Counts dark and bright bytes".into()),
            version: MODEL_VERSION.to_owned(),
            customizations: Vec::new(),
        };
        ListComputeModelsResponse {
            models: vec![model],
        }
    }

    fn on_get_jobs(&self, request: GetJobsRequest) -> GetJobsResponse {
        let state = |job_id: String| {
            let state = if self.jobs.is_done(&job_id) {
                JobState::Done
            } else {
                JobState::Unknown
            };
            Job {
                job_id,
                state: state.into(),
                ..Default::default()
            }
        };
        GetJobsResponse {
            jobs: request.job_ids.into_iter().map(state).collect(),
        }
    }

    fn on_get_job_result(
        &self,
        request: &GetJobResultRequest,
    ) -> Result<GetJobResultResponse, CallError> {
        let outbox = &self.session.outbox_dir;
        Ok(self.jobs.result(&request.job_id, outbox)?)
    }

    fn on_end_job(&self, request: &EndJobRequest) -> Result<EndJobResponse, CallError> {
        self.jobs.end(&request.job_id)?;
        Ok(EndJobResponse {})
    }
}

impl Plugin for Compute {
    async fn get_compute_state(
        &self,
        _: GetComputeStateRequest,
    ) -> Result<GetComputeStateResponse, CallError> {
        Ok(GetComputeStateResponse {
            version: MODEL_VERSION.to_owned(),
            remaining_images: None,
            problem: self.problem().await?,
        })
    }

    fn list_compute_models(
        &self,
        _: ListComputeModelsRequest,
    ) -> impl Future<Output = Result<ListComputeModelsResponse, CallError>> + Send {
        ready(Ok(Self::on_list_compute_models()))
    }

    async fn start_job(&self, request: StartJobRequest) -> Result<StartJobResponse, CallError> {
        if let Some(problem) = self.problem().await? {
            return Err(CallError::Failed(problem));
        }
        let model = request.model.unwrap_or_default();
        if model.model_id != MODEL {
            return Err(CallError::InvalidPayload("unknown model".to_owned()));
        }
        let image = request.image.unwrap_or_default();
        let image = self.session.inbox_dir.join(image.staged_name);
        let computed = self.jobs.compute(&request.job_id, &image, &model);
        computed?;
        Ok(StartJobResponse {})
    }

    fn get_jobs(
        &self,
        request: GetJobsRequest,
    ) -> impl Future<Output = Result<GetJobsResponse, CallError>> + Send {
        ready(Ok(self.on_get_jobs(request)))
    }

    fn get_job_result(
        &self,
        request: GetJobResultRequest,
    ) -> impl Future<Output = Result<GetJobResultResponse, CallError>> + Send {
        ready(self.on_get_job_result(&request))
    }

    fn end_job(
        &self,
        request: EndJobRequest,
    ) -> impl Future<Output = Result<EndJobResponse, CallError>> + Send {
        ready(self.on_end_job(&request))
    }

    async fn build_report(
        &self,
        request: BuildReportRequest,
    ) -> Result<BuildReportResponse, CallError> {
        let app = &self.session.app;
        let mut report = format!("{}\n", request.name);
        for series_id in request.series_ids {
            let series = app.get_series(GetSeriesRequest { series_id }).await;
            for image in series?.images {
                let results = app.get_results(GetResultsRequest {
                    image_id: image.id,
                    with_pictures: request.include_images,
                });
                let results = results.await?.results;
                let values: usize = results.iter().map(|result| result.values().count()).sum();
                report.extend([image.file_name, format!(": {values}\n")]);
            }
        }
        let staged_name = "report.txt".to_owned();
        let target = self.session.outbox_dir.join(&staged_name);
        std::fs::write(target, report)?;
        Ok(BuildReportResponse {
            files: vec![NamedFile {
                file_name: format!("{}.txt", request.name),
                staged_name,
            }],
        })
    }
}
