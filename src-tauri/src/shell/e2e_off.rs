use std::future::{Ready, ready};
use std::sync::Arc;

use mivia_store::SqliteStore;
use tauri::AppHandle;

use super::launch::Launch;

pub(crate) const fn no_suspend() -> bool {
    false
}

pub(crate) const fn plugin_package() -> Option<String> {
    None
}

pub(crate) const fn plugin_browser_args() -> Option<String> {
    None
}

pub(crate) const fn cdp_port() -> Option<u16> {
    None
}

pub(crate) const fn browser_args() -> Option<String> {
    None
}

pub(crate) const fn origin() -> Option<String> {
    None
}

pub(crate) const fn picked_folder() -> Option<String> {
    None
}

pub(crate) const fn sign_in_url_file() -> Option<String> {
    None
}

pub(crate) fn prepare(_: &AppHandle, _: &Arc<SqliteStore>, _: &Launch) -> Ready<()> {
    ready(())
}
