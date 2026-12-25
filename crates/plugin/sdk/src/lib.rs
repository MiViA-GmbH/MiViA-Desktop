#![cfg(windows)]

mod app;
mod capability;
mod generated {
    include!(concat!(env!("OUT_DIR"), "/codegen.rs"));
}
pub mod link;
mod serve;
mod start;

use prost as _;
use tonic_prost as _;

pub use app::{App, AppError};
pub use capability::Capability;
pub use generated::v1;
pub use serve::{CallError, Plugin, RunError, Session, run};
pub use start::{PROTOCOL, Start};
