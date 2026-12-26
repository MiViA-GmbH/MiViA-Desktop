#![cfg(windows)]

mod guard;
mod manifest;
mod package;
mod process;
mod provide;
mod store;

use flate2 as _;

pub use manifest::{
    Choice, CommandTarget, Field, FieldKind, Manifest, ManifestError, MenuCommand, Provided,
};
pub use mivia_plugin_sdk::v1::app_server::App as AppApi;
pub use package::{PackageError, pack};
pub use process::{Place, PluginError, Running, StartError, start};
pub use store::{Installed, PluginStore, Trust, Verified};
pub use tonic::{Request, Response, Status, async_trait};
