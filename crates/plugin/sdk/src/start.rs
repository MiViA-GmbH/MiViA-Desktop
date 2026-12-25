use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const PROTOCOL: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Start {
    pub protocol: u32,
    pub plugin_pipe: String,
    pub app_pipe: String,
    pub data_dir: PathBuf,
    pub staging_dir: PathBuf,
    pub language: String,
}
