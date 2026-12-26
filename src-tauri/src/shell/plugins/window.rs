use std::borrow::Cow;

use mivia_plugin_host::{Manifest, PackageError, PluginError};
use serde::Serialize;
use serde_json::Value;
use tauri::http::response::Builder;
use tauri::http::{Request, Response, StatusCode, header};
use tauri::webview::{NewWindowResponse, PermissionResponse};
use tauri::{
    AppHandle, Manager, UriSchemeContext, UriSchemeResponder, Url, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Wry,
};

use super::{UseError, blocking, own_files, release, using};
use crate::shell::cx::Cx;
use crate::shell::window::NO_PEER_CONNECTIONS;
#[cfg(feature = "e2e")]
use crate::shell::window::WRY_DEFAULT_ARGS;

pub(crate) const SCHEME: &str = "mivia-plugin";
const LABEL_PREFIX: &str = "plugin-";
const HOST: &str = "mivia-plugin.localhost";
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
    img-src 'self' data: blob:; font-src 'self'; connect-src 'self' ipc: http://ipc.localhost; \
    worker-src 'self'; frame-src 'none'; base-uri 'none'; form-action 'none'";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CallFailure {
    code: &'static str,
    message: String,
}

pub(super) fn label(id: &str) -> String {
    format!("{LABEL_PREFIX}{id}")
}

fn own_page(url: &Url) -> bool {
    url.scheme() == "http" && url.host_str() == Some(HOST)
}

fn split(window: &str) -> (&str, &str) {
    window
        .rfind('/')
        .and_then(|at| window.split_at_checked(at + 1))
        .unwrap_or(("", window))
}

pub(super) fn mime(path: &str) -> &'static str {
    match path.rsplit_once('.').map(|(_, extension)| extension) {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn answer(status: StatusCode, mime: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    let answer = head(status, mime).body(body);
    answer.unwrap_or_default()
}

pub(super) fn head(status: StatusCode, mime: &str) -> Builder {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_SECURITY_POLICY, CSP)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store")
}

fn decoded(path: &str) -> Option<String> {
    let path = path.trim_start_matches('/');
    let text = percent_encoding::percent_decode_str(path).decode_utf8();
    text.ok().map(Cow::into_owned)
}

pub(crate) fn serve(
    context: &UriSchemeContext<'_, Wry>,
    request: &Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = context.app_handle().clone();
    let id = context
        .webview_label()
        .strip_prefix(LABEL_PREFIX)
        .map(str::to_owned);
    let path = decoded(request.uri().path());
    let range = request.headers().get(header::RANGE);
    let range = range
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    tauri::async_runtime::spawn(async move {
        let found = match id.zip(path) {
            Some((id, path)) => match path.strip_prefix(own_files::PREFIX) {
                Some(file) => own_files::serve(&app, id, file.to_owned(), range).await,
                None => page(&app, id, path).await,
            },
            None => None,
        };
        let missing = || answer(StatusCode::NOT_FOUND, "text/plain", Vec::new());
        responder.respond(found.unwrap_or_else(missing));
    });
}

async fn page(app: &AppHandle, id: String, path: String) -> Option<Response<Vec<u8>>> {
    let manifest = manifest(app, &id)?;
    let (folder, _) = split(manifest.window.as_deref()?);
    let file = format!("{folder}{path}");
    let kind = mime(&path);
    let read = blocking(app, move |plugins| plugins.store.read_file(&id, &file)).await;
    match read.and_then(|bytes| Ok(bytes?)) {
        Ok(bytes) => Some(answer(StatusCode::OK, kind, bytes)),
        Err(error) => {
            tracing::warn!(%error, "plugin.pageMissing");
            None
        }
    }
}

fn manifest(app: &AppHandle, id: &str) -> Option<Manifest> {
    let installed = app.state::<Cx>().plugins.installed();
    installed.into_iter().find(|manifest| manifest.id == id)
}

fn build(app: &AppHandle, manifest: &Manifest, url: Url) -> tauri::Result<WebviewWindow> {
    let data = app
        .state::<Cx>()
        .plugins
        .data_dir(&manifest.id)
        .join("webview");
    let builder =
        WebviewWindowBuilder::new(app, label(&manifest.id), WebviewUrl::CustomProtocol(url));
    #[cfg(feature = "e2e")]
    let builder = match crate::shell::e2e::plugin_cdp_port() {
        Some(port) => builder.additional_browser_args(&format!(
            "{WRY_DEFAULT_ARGS} --remote-debugging-port={port}"
        )),
        None => builder,
    };
    builder
        .title(&manifest.name)
        .inner_size(900.0, 640.0)
        .min_inner_size(480.0, 320.0)
        .data_directory(data)
        .on_navigation(own_page)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .on_permission_request(|_, _| PermissionResponse::Deny)
        .general_autofill_enabled(false)
        .initialization_script_for_all_frames(NO_PEER_CONNECTIONS)
        .build()
}

pub(super) async fn open(app: &AppHandle, id: &str) -> Result<(), UseError> {
    using(app, id, async |_| Ok(())).await?;
    if let Err(error) = show(app, id) {
        app.state::<Cx>().plugins.stop(id).await;
        return Err(error);
    }
    Ok(())
}

pub(super) fn show(app: &AppHandle, id: &str) -> Result<(), UseError> {
    if let Some(window) = app.get_webview_window(&label(id)) {
        drop(window.unminimize().and_then(|()| window.set_focus()));
        return Ok(());
    }
    let manifest = manifest(app, id).ok_or(PackageError::NotInstalled)?;
    let page = manifest
        .window
        .as_deref()
        .ok_or(PackageError::NotInstalled)?;
    let (_, page) = split(page);
    let url = format!("{SCHEME}://localhost/{page}");
    let url = Url::parse(&url).map_err(|_| UseError::Task)?;
    build(app, &manifest, url).map(drop).map_err(|error| {
        tracing::error!(%error, plugin = id, "plugin.windowFailed");
        UseError::Task
    })
}

pub(super) fn send(app: &AppHandle, id: &str, name: &str, payload: &Value) -> tauri::Result<()> {
    let detail = serde_json::json!({ "name": name, "payload": payload });
    let script =
        format!("window.dispatchEvent(new CustomEvent('plugin-message', {{ detail: {detail} }}))");
    match app.get_webview_window(&label(id)) {
        Some(window) => window.eval(script),
        None => Ok(()),
    }
}

pub(super) fn close(app: &AppHandle, id: &str) {
    if let Some(window) = app.get_webview_window(&label(id))
        && let Err(error) = window.destroy()
    {
        tracing::warn!(%error, plugin = id, "plugin.closeFailed");
    }
}

pub(crate) fn closed(app: &AppHandle, label: &str) {
    let Some(id) = label.strip_prefix(LABEL_PREFIX).map(str::to_owned) else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move { release(&app, &id).await });
}

pub(crate) async fn call(
    window: &WebviewWindow,
    method: &str,
    payload: Value,
) -> Result<Value, CallFailure> {
    let id = window
        .label()
        .strip_prefix(LABEL_PREFIX)
        .unwrap_or_default();
    let answer = using(window.app_handle(), id, async |plugin| {
        plugin.call(method, payload.to_string()).await
    });
    let answer = answer.await.map_err(call_failure)?;
    serde_json::from_str(&answer).map_err(|error| CallFailure {
        code: "failed",
        message: error.to_string(),
    })
}

fn call_failure(error: UseError) -> CallFailure {
    let (code, message) = match error {
        UseError::Plugin(PluginError::Failed(problem)) => {
            ("failed", problem.shown("en").to_owned())
        }
        UseError::Plugin(PluginError::InvalidPayload(text)) => ("invalidPayload", text),
        UseError::Plugin(PluginError::UnknownMethod) => ("unknownMethod", String::new()),
        other @ (UseError::Plugin(
            PluginError::Gone | PluginError::NotDeclared | PluginError::Incomplete(_),
        )
        | UseError::Package(_)
        | UseError::Start(_)
        | UseError::Task
        | UseError::Held) => ("gone", other.to_string()),
    };
    CallFailure { code, message }
}

#[cfg(test)]
mod tests {
    use super::{Url, decoded, own_page, split};

    #[test]
    fn a_path_is_decoded_once() {
        let read = |path: &str| decoded(path).unwrap();
        assert_eq!(read("/own/files/Probe%201.png"), "own/files/Probe 1.png");
        assert_eq!(
            read("/own/files/Gr%C3%B6%C3%9Fe.png"),
            "own/files/Größe.png"
        );
        assert_eq!(read("/own/files/%252e%252e/a"), "own/files/%2e%2e/a");
        assert_eq!(read("/own/files/%2e%2e%2fa"), "own/files/../a");
        assert_eq!(decoded("/own/files/%ff.png"), None);
    }

    #[test]
    fn a_plugin_page_stays_on_its_own_address() {
        let own = |text: &str| own_page(&Url::parse(text).unwrap());
        assert!(own("http://mivia-plugin.localhost/index.html"));
        for other in [
            "http://tauri.localhost/index.html",
            "https://mivia-plugin.localhost/",
            "http://mivia-plugin.localhost.evil.example/",
            "https://example.com/",
            "file:///C:/a.html",
        ] {
            assert!(!own(other), "{other}");
        }
    }

    #[test]
    fn pages_are_read_next_to_the_start_page() {
        assert_eq!(split("ui/index.html"), ("ui/", "index.html"));
        assert_eq!(split("index.html"), ("", "index.html"));
    }
}
