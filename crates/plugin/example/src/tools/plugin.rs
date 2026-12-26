use std::future::{Future, ready};

use mivia_plugin_sdk::v1::part::Part as Content;
use mivia_plugin_sdk::v1::{
    CheckImageRequest, CheckImageResponse, ConvertImageRequest, ConvertImageResponse,
    ConvertedImage, DescribeImageRequest, DescribeImageResponse, Detail, ExportSeriesRequest,
    ExportSeriesResponse, ExtendResultRequest, ExtendResultResponse, GetDetailsRequest,
    GetDetailsResponse, ImageData, StagedImage, Value, Values, Verdict, value,
};
use mivia_plugin_sdk::{CallError, Plugin, Session};

use crate::image;

const SMALL: u64 = 1000;

pub(crate) struct Tools {
    session: Session,
}

impl Tools {
    pub(crate) const fn new(session: Session) -> Self {
        Self { session }
    }

    fn scale(&self, image: &StagedImage) -> Result<ImageData, CallError> {
        let size = self.size(image)?;
        Ok(ImageData {
            micrometers_per_pixel: Some(0.5),
            values: vec![named("ORDER", "Order", format!("A-{size}"))],
        })
    }

    fn size(&self, image: &StagedImage) -> Result<u64, CallError> {
        let path = self.session.staging_dir.join(&image.staged_name);
        Ok(std::fs::metadata(path).map_err(failed)?.len())
    }

    fn on_convert_image(
        &self,
        request: ConvertImageRequest,
    ) -> Result<ConvertImageResponse, CallError> {
        let file = request.file.unwrap_or_default();
        self.size(&file)?;
        let image = StagedImage {
            staged_name: format!("{}.png", file.staged_name),
            file_name: format!("{}.png", file.file_name),
        };
        let target = self.session.staging_dir.join(&image.staged_name);
        image::write_test_image(&target).map_err(failed)?;
        Ok(ConvertImageResponse {
            images: vec![ConvertedImage {
                data: Some(self.scale(&image)?),
                image: Some(image),
            }],
        })
    }

    fn on_check_image(&self, request: CheckImageRequest) -> Result<CheckImageResponse, CallError> {
        let small = self.size(&request.image.unwrap_or_default())? < SMALL;
        let (verdict, text) = if small {
            (Verdict::Warn, "The image is small.")
        } else {
            (Verdict::Accept, "")
        };
        Ok(CheckImageResponse {
            verdict: verdict.into(),
            text: text.to_owned(),
        })
    }

    fn on_describe_image(
        &self,
        request: DescribeImageRequest,
    ) -> Result<DescribeImageResponse, CallError> {
        let data = self.scale(&request.image.unwrap_or_default())?;
        Ok(DescribeImageResponse { data: Some(data) })
    }

    fn on_extend_result(request: ExtendResultRequest) -> ExtendResultResponse {
        let count = request.result.unwrap_or_default().values().count();
        let grade = named("GRADE", "Grade", format!("{count} of 1"));
        let grade = Values {
            values: vec![grade],
        };
        ExtendResultResponse {
            parts: vec![Content::Values(grade).into()],
        }
    }

    fn on_export_series(
        &self,
        request: &ExportSeriesRequest,
    ) -> Result<ExportSeriesResponse, CallError> {
        let file = self.session.data_dir.join("exported.txt");
        std::fs::write(file, &request.series_id).map_err(failed)?;
        Ok(ExportSeriesResponse {
            text: format!("Sent as order {}", request.series_id),
        })
    }

    fn on_get_details() -> GetDetailsResponse {
        let order = Detail {
            label: "Order".to_owned(),
            value: "A-17".to_owned(),
            url: "https://lims.example/orders/A-17".to_owned(),
        };
        GetDetailsResponse {
            details: vec![order],
        }
    }
}

impl Plugin for Tools {
    fn convert_image(
        &self,
        request: ConvertImageRequest,
    ) -> impl Future<Output = Result<ConvertImageResponse, CallError>> + Send {
        ready(self.on_convert_image(request))
    }

    fn check_image(
        &self,
        request: CheckImageRequest,
    ) -> impl Future<Output = Result<CheckImageResponse, CallError>> + Send {
        ready(self.on_check_image(request))
    }

    fn describe_image(
        &self,
        request: DescribeImageRequest,
    ) -> impl Future<Output = Result<DescribeImageResponse, CallError>> + Send {
        ready(self.on_describe_image(request))
    }

    fn extend_result(
        &self,
        request: ExtendResultRequest,
    ) -> impl Future<Output = Result<ExtendResultResponse, CallError>> + Send {
        ready(Ok(Self::on_extend_result(request)))
    }

    fn export_series(
        &self,
        request: ExportSeriesRequest,
    ) -> impl Future<Output = Result<ExportSeriesResponse, CallError>> + Send {
        ready(self.on_export_series(&request))
    }

    fn get_details(
        &self,
        _: GetDetailsRequest,
    ) -> impl Future<Output = Result<GetDetailsResponse, CallError>> + Send {
        ready(Ok(Self::on_get_details()))
    }
}

fn named(key: &str, label: &str, text: String) -> Value {
    Value {
        key: key.to_owned(),
        label: label.to_owned(),
        value: Some(value::Value::Text(text)),
        ..Default::default()
    }
}

fn failed(error: impl std::fmt::Display) -> CallError {
    CallError::Failed(error.to_string())
}
