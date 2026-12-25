use mivia_ports::ipc::error::AppError;
use mivia_ports::ipc::plugins::{PluginOffer, PluginsView};
use serde_json::Value;
use tauri::{AppHandle, State, WebviewWindow};

use crate::shell::cx::Cx;
use crate::shell::plugins;

#[tauri::command]
#[specta::specta]
pub(crate) async fn list_plugins(cx: State<'_, Cx>) -> Result<PluginsView, AppError> {
    Ok(plugins::list(&cx).await)
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn pick_plugin(app: AppHandle) -> Result<Option<PluginOffer>, AppError> {
    plugins::pick(&app).await
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn install_plugin(
    app: AppHandle,
    pick_id: String,
) -> Result<PluginsView, AppError> {
    plugins::install(&app, &pick_id).await
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn remove_plugin(app: AppHandle, id: String) -> Result<PluginsView, AppError> {
    plugins::remove(&app, id).await
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn open_plugin(app: AppHandle, id: String) -> Result<(), AppError> {
    plugins::open(&app, &id).await
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn run_plugin_command(
    app: AppHandle,
    id: String,
    command: String,
    series: String,
) -> Result<(), AppError> {
    plugins::command(&app, &id, &command, series).await
}

#[tauri::command]
pub(crate) async fn plugin_call(
    window: WebviewWindow,
    method: String,
    payload: Value,
) -> Result<Value, plugins::CallFailure> {
    plugins::call(&window, &method, payload).await
}
