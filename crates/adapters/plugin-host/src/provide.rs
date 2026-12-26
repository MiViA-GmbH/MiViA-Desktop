use std::path::Path;

use mivia_plugin_sdk::{Capability, staged_file, v1};

use crate::process::{PluginError, Running, failure};

macro_rules! provided {
    ($($name:ident($request:ident) -> $response:ident: $point:ident),+ $(,)?) => {
        impl Running {
            $(pub async fn $name(&self, request: v1::$request) -> Result<v1::$response, PluginError> {
                self.require_provided(Capability::$point, &request.provider)?;
                let answer = self.client.clone().$name(request).await;
                Ok(answer.map_err(|status| failure(&status))?.into_inner())
            })+
        }
    };
}

provided! {
    start_source(StartSourceRequest) -> StartSourceResponse: SourceProvide,
    stop_source(StopSourceRequest) -> StopSourceResponse: SourceProvide,
    convert_image(ConvertImageRequest) -> ConvertImageResponse: FormatProvide,
    check_image(CheckImageRequest) -> CheckImageResponse: ImageCheck,
    describe_image(DescribeImageRequest) -> DescribeImageResponse: ImageDescribe,
    get_compute_state(GetComputeStateRequest) -> GetComputeStateResponse: ComputeProvide,
    list_compute_models(ListComputeModelsRequest) -> ListComputeModelsResponse: ComputeProvide,
    start_job(StartJobRequest) -> StartJobResponse: ComputeProvide,
    get_jobs(GetJobsRequest) -> GetJobsResponse: ComputeProvide,
    end_job(EndJobRequest) -> EndJobResponse: ComputeProvide,
    extend_result(ExtendResultRequest) -> ExtendResultResponse: ResultsExtend,
    build_report(BuildReportRequest) -> BuildReportResponse: ReportProvide,
    export_series(ExportSeriesRequest) -> ExportSeriesResponse: ExportProvide,
    get_details(GetDetailsRequest) -> GetDetailsResponse: DetailsProvide,
}

impl Running {
    fn require_provided(&self, point: Capability, provider: &str) -> Result<(), PluginError> {
        if self.manifest().provides(point, provider) {
            Ok(())
        } else {
            Err(PluginError::NotDeclared)
        }
    }

    pub async fn check_settings(
        &self,
        request: v1::CheckSettingsRequest,
    ) -> Result<v1::CheckSettingsResponse, PluginError> {
        self.require(Some(Capability::SettingsOwn))?;
        let answer = self.client.clone().check_settings(request).await;
        let answer = answer.map_err(|status| failure(&status));
        if answer.as_ref().err() == Some(&PluginError::UnknownMethod) {
            return Ok(v1::CheckSettingsResponse::default());
        }
        answer.map(tonic::Response::into_inner)
    }

    pub async fn get_job_result(
        &self,
        request: v1::GetJobResultRequest,
    ) -> Result<v1::GetJobResultResponse, PluginError> {
        self.require_provided(Capability::ComputeProvide, &request.provider)?;
        let answer = self.client.clone().get_job_result(request).await;
        let answer = answer.map_err(|status| failure(&status))?.into_inner();
        let staging = self.staging_dir.clone();
        let check = tokio::task::spawn_blocking(move || match first_gap(&staging, &answer) {
            Some(name) => Err(PluginError::Incomplete(name)),
            None => Ok(answer),
        });
        check.await.map_err(|_| PluginError::Gone)?
    }
}

fn first_gap(staging: &Path, answer: &v1::GetJobResultResponse) -> Option<String> {
    let broken = |file: &&v1::StagedFile| !is_whole(staging, file);
    if let Some(file) = answer.files.iter().find(broken) {
        return Some(file.staged_name.clone());
    }
    let listed = |name: &str| answer.files.iter().any(|file| file.staged_name == name);
    let Some(result) = answer.result.as_ref() else {
        return Some(String::new());
    };
    let mut names = result.pictures().map(|picture| &picture.staged_name);
    names.find(|name| !listed(name)).cloned()
}

fn is_whole(staging: &Path, file: &v1::StagedFile) -> bool {
    if !is_plain(&file.staged_name) {
        return false;
    }
    staged_file(staging, &file.staged_name).is_ok_and(|found| found == *file)
}

fn is_plain(name: &str) -> bool {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_');
    !name.starts_with('.') && !name.is_empty() && name.bytes().all(plain)
}

#[cfg(test)]
mod tests {
    use mivia_plugin_sdk::v1::part::Part as Content;
    use mivia_plugin_sdk::v1::{GetJobResultResponse, Picture, Result as Computed};
    use mivia_plugin_sdk::{staged_file, v1::StagedFile};

    use super::first_gap;

    #[test]
    fn a_result_with_a_missing_or_changed_file_is_not_complete() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.png"), "image").unwrap();
        let whole = staged_file(dir.path(), "a.png").unwrap();
        let answer = |files: Vec<StagedFile>| {
            let picture = Picture {
                staged_name: "a.png".to_owned(),
                ..Default::default()
            };
            let result = Computed {
                parts: vec![Content::Picture(picture).into()],
                ..Default::default()
            };
            GetJobResultResponse {
                result: Some(result),
                files,
            }
        };
        let gap = |files| first_gap(dir.path(), &answer(files));
        assert_eq!(gap(vec![whole.clone()]), None);
        assert_eq!(gap(Vec::new()), Some("a.png".to_owned()));
        for name in ["b.png", "..\\a.png", ".a.png"] {
            let mut other = whole.clone();
            other.staged_name = name.to_owned();
            assert_eq!(gap(vec![other]), Some(name.to_owned()));
        }
        std::fs::write(dir.path().join("a.png"), "IMAGE").unwrap();
        assert_eq!(gap(vec![whole]), Some("a.png".to_owned()));
        let empty = GetJobResultResponse::default();
        assert_eq!(first_gap(dir.path(), &empty), Some(String::new()));
    }
}
