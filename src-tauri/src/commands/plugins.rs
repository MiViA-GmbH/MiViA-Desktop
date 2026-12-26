use mivia_ports::ipc::error::AppError;
use mivia_ports::ipc::folders::NewFolderInput;
use mivia_ports::ipc::plugins::{
    FieldInput, FieldView, FormOutcome, PluginOffer, PluginsView, SourceInput,
};
use serde_json::Value;
use tauri::{AppHandle, WebviewWindow};

use crate::shell::plugins;

#[tauri::command]
#[specta::specta]
pub(crate) async fn list_plugins(app: AppHandle) -> Result<PluginsView, AppError> {
    Ok(plugins::list(&app).await)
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
) -> Result<Option<String>, AppError> {
    plugins::command(&app, &id, &command, series).await
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn get_plugin_settings(
    app: AppHandle,
    id: String,
) -> Result<Vec<FieldView>, AppError> {
    plugins::settings(&app, &id).await
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn save_plugin_settings(
    app: AppHandle,
    id: String,
    values: Vec<FieldInput>,
) -> Result<FormOutcome, AppError> {
    plugins::save_settings(&app, &id, values).await
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn add_plugin_source(
    app: AppHandle,
    folder: NewFolderInput,
    source: SourceInput,
) -> Result<FormOutcome, AppError> {
    plugins::add_source(&app, folder, source).await
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn get_plugin_source(
    app: AppHandle,
    id: String,
    folder: String,
) -> Result<Vec<FieldView>, AppError> {
    plugins::source(&app, &id, &folder).await
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn save_plugin_source(
    app: AppHandle,
    id: String,
    folder: String,
    values: Vec<FieldInput>,
) -> Result<FormOutcome, AppError> {
    plugins::save_source(&app, &id, folder, values).await
}

#[tauri::command]
pub(crate) async fn plugin_call(
    window: WebviewWindow,
    method: String,
    payload: Value,
) -> Result<Value, plugins::CallFailure> {
    plugins::call(&window, &method, payload).await
}
