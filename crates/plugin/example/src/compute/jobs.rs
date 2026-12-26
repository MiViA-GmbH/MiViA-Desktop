use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use mivia_plugin_sdk::staged_file;
use mivia_plugin_sdk::v1::bin::X;
use mivia_plugin_sdk::v1::part::Part as Content;
use mivia_plugin_sdk::v1::{
    Axis, Bin, GetJobResultResponse, Histogram, ModelChoice, Picture, Result as Computed,
    StagedImage, Value, Values, value,
};

pub(crate) const MODEL_VERSION: &str = "1.0.0";
const PICTURE: &str = "picture.png";
const MODEL: &str = "model.txt";
const DARK: u8 = 128;

pub(crate) struct Jobs {
    root: PathBuf,
}

impl Jobs {
    pub(crate) fn new(data_dir: &Path) -> Self {
        Self {
            root: data_dir.join("jobs"),
        }
    }

    fn place(&self, job_id: &str) -> io::Result<PathBuf> {
        let plain = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-';
        if job_id.is_empty() || !job_id.bytes().all(plain) {
            return Err(io::Error::other("the job number is not valid"));
        }
        Ok(self.root.join(job_id))
    }

    pub(crate) fn is_done(&self, job_id: &str) -> bool {
        self.place(job_id).is_ok_and(|place| place.exists())
    }

    pub(crate) fn compute(
        &self,
        job_id: &str,
        image: &Path,
        model: &ModelChoice,
    ) -> io::Result<()> {
        let place = self.place(job_id)?;
        if place.exists() {
            return Ok(());
        }
        let next = place.with_extension("next");
        fs::create_dir_all(&next)?;
        fs::copy(image, next.join(PICTURE))?;
        fs::write(next.join(MODEL), &model.model_id)?;
        let mut log = fs::File::options()
            .create(true)
            .append(true)
            .open(self.root.join("computed.txt"))?;
        writeln!(log, "{job_id}")?;
        fs::rename(next, place)
    }

    pub(crate) fn result(&self, job_id: &str, staging: &Path) -> io::Result<GetJobResultResponse> {
        let place = self.place(job_id)?;
        let bytes = fs::read(place.join(PICTURE))?;
        let staged_name = format!("{job_id}-{PICTURE}");
        fs::write(staging.join(&staged_name), &bytes)?;
        let dark = bytes.iter().filter(|byte| **byte < DARK).count();
        let picture = Picture {
            label: "Checked area".to_owned(),
            staged_name: staged_name.clone(),
            ..Default::default()
        };
        let parts = [
            Content::Values(size(bytes.len())),
            Content::Picture(picture),
            Content::Histogram(histogram(dark, bytes.len() - dark)),
        ];
        Ok(GetJobResultResponse {
            result: Some(Computed {
                model: Some(ModelChoice {
                    model_id: fs::read_to_string(place.join(MODEL))?,
                    customization_id: None,
                }),
                model_version: MODEL_VERSION.to_owned(),
                parts: parts.into_iter().map(Into::into).collect(),
            }),
            files: vec![staged_file(staging, &staged_name)?],
        })
    }

    pub(crate) fn end(&self, job_id: &str) -> io::Result<()> {
        match fs::remove_dir_all(self.place(job_id)?) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            Ok(()) | Err(_) => Ok(()),
        }
    }
}

pub(crate) fn staged_path(staging: &Path, image: &StagedImage) -> PathBuf {
    staging.join(&image.staged_name)
}

fn count(items: usize) -> f64 {
    f64::from(u32::try_from(items).unwrap_or(u32::MAX))
}

fn size(bytes: usize) -> Values {
    let size = Value {
        key: "SIZE".to_owned(),
        label: "Size".to_owned(),
        unit: "B".to_owned(),
        value: Some(value::Value::Number(count(bytes))),
        ..Default::default()
    };
    Values { values: vec![size] }
}

fn histogram(dark: usize, bright: usize) -> Histogram {
    let bin = |name: &str, amount: usize| Bin {
        x: Some(X::Text(name.to_owned())),
        y: count(amount),
        ..Default::default()
    };
    Histogram {
        label: "Brightness".to_owned(),
        y: Some(Axis {
            label: "Bytes".to_owned(),
            ..Default::default()
        }),
        bins: vec![bin("dark", dark), bin("bright", bright)],
        ..Default::default()
    }
}
