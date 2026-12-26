#![cfg(windows)]

mod app;
mod capability;
#[cfg(test)]
mod contract;
mod data;
mod files;
mod generated {
    include!(concat!(env!("OUT_DIR"), "/codegen.rs"));
}
pub mod link;
mod plugin;
mod serve;
mod start;

use prost as _;
use tonic_prost as _;

pub use app::{App, AppError};
pub use capability::Capability;
pub use files::{sha256, staged_file};
pub use generated::v1;
pub use plugin::Plugin;
pub use serve::{CallError, RunError, Session, run};
pub use start::{OLDEST_SDK_VERSION, SDK_VERSION, Start};
