use std::future::{Future, ready};

use mivia_plugin_sdk::v1::part::Part as Content;
use mivia_plugin_sdk::v1::target::Target as On;
use mivia_plugin_sdk::v1::{
    ConvertImageRequest, ConvertImageResponse, ConvertedImage, CopyImageRequest, ExportOutcome,
    ExportSeriesRequest, ExportSeriesResponse, ImageData, NamedFile, Problem, ProblemKind,
    RunCommandResponse, SaveResultRequest, Target, Text, Value, Values, Verdict, value,
};
use mivia_plugin_sdk::{CallError, Plugin, Session};

use crate::image;

const LARGEST: u32 = 1000;
const UNKNOWN_SERIES: &str = "404";

pub(crate) struct Tools {
    session: Session,
}

impl Tools {
    pub(crate) const fn new(session: Session) -> Self {
        Self { session }
    }

    fn convert(&self, request: ConvertImageRequest) -> Result<ConvertImageResponse, CallError> {
        let file = request.file.unwrap_or_default();
        let scenes = std::fs::read_to_string(self.session.inbox_dir.join(&file.staged_name))?;
        let images = scenes.lines().enumerate().map(|(number, scene)| {
            if scene == "broken" {
                let problem = Problem::new(ProblemKind::Image, "The scene is damaged.");
                return Ok(ConvertedImage {
                    problem: Some(problem),
                    ..Default::default()
                });
            }
            let staged_name = format!("{}-{number}.png", file.staged_name);
            image::write_test_image(&self.session.outbox_dir.join(&staged_name))?;
            Ok(ConvertedImage {
                image: Some(NamedFile {
                    staged_name,
                    file_name: format!("{} {number}.png", file.file_name),
                }),
                data: Some(ImageData {
                    micrometers_per_pixel: Some(0.5),
                    ..Default::default()
                }),
                problem: None,
            })
        });
        let images: Result<_, CallError> = images.collect();
        Ok(ConvertImageResponse { images: images? })
    }

    fn export(&self, request: &ExportSeriesRequest) -> Result<ExportSeriesResponse, CallError> {
        if request.series_id == UNKNOWN_SERIES {
            return Ok(ExportSeriesResponse {
                outcome: ExportOutcome::Rejected.into(),
                text: Some(Text::new("No order found", "Kein Auftrag gefunden")),
                url: String::new(),
            });
        }
        let sent = self.session.data_dir.join(&request.series_id);
        if request.resend || !sent.exists() {
            let count = std::fs::read_to_string(&sent).map_or(0, |sent| sent.len());
            std::fs::write(&sent, "x".repeat(count + 1))?;
        }
        Ok(ExportSeriesResponse {
            outcome: ExportOutcome::Sent.into(),
            text: Some(format!("Order {}", request.series_id).into()),
            url: format!("https://lims.example/orders/{}", request.series_id),
        })
    }

    async fn measure(&self, image_id: String) -> Result<RunCommandResponse, CallError> {
        let app = &self.session.app;
        let copy = CopyImageRequest {
            image_id: image_id.clone(),
        };
        let image = app.copy_image(copy).await?.image.unwrap_or_default();
        let bytes = std::fs::read(self.session.inbox_dir.join(image.staged_name))?;
        let size = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
        let verdict = if size <= LARGEST {
            Verdict::Passed
        } else {
            Verdict::Failed
        };
        let size = Value {
            key: "SIZE".to_owned(),
            label: Some(Text::new("Size", "Größe")),
            unit: "B".to_owned(),
            value: Some(value::Value::Number(f64::from(size))),
            verdict: verdict.into(),
            ..Default::default()
        };
        let values = Values { values: vec![size] };
        let result = SaveResultRequest {
            target: Some(Target {
                target: Some(On::ImageId(image_id)),
            }),
            name: "size".to_owned(),
            title: Some("Size check".into()),
            parts: vec![Content::Values(values).into()],
            verdict: verdict.into(),
        };
        app.save_result(result).await?;
        Ok(RunCommandResponse {
            text: Some(Text::new("Measured", "Gemessen")),
        })
    }
}

impl Plugin for Tools {
    async fn command(
        &self,
        command: &str,
        target: Target,
    ) -> Result<RunCommandResponse, CallError> {
        match (command, target.target) {
            ("measure", Some(On::ImageId(image_id))) => self.measure(image_id).await,
            _ => Err(CallError::UnknownMethod),
        }
    }

    fn convert_image(
        &self,
        request: ConvertImageRequest,
    ) -> impl Future<Output = Result<ConvertImageResponse, CallError>> + Send {
        ready(self.convert(request))
    }

    fn export_series(
        &self,
        request: ExportSeriesRequest,
    ) -> impl Future<Output = Result<ExportSeriesResponse, CallError>> + Send {
        ready(self.export(&request))
    }
}
