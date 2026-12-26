use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const SDK_VERSION: u32 = 1;
pub const OLDEST_SDK_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Start {
    pub sdk: u32,
    pub plugin_pipe: String,
    pub app_pipe: String,
    pub data_dir: PathBuf,
    pub inbox_dir: PathBuf,
    pub outbox_dir: PathBuf,
    pub language: String,
}
