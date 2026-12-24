use reqwest::header::{
    ACCEPT, ACCEPT_LANGUAGE, AUTHORIZATION, CONTENT_ENCODING, CONTENT_TYPE, HeaderMap, HeaderValue,
    IF_NONE_MATCH,
};
use reqwest::multipart::{Form, Part};
use reqwest::{Body, Client, RequestBuilder};
use serde::{Deserialize, Serialize};

const JSON: &str = "application/json";

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub version: String,
    #[serde(default)]
    pub min_desktop_version: Option<String>,
    #[serde(default)]
    pub max_upload_size_mb: Option<u32>,
    #[serde(default)]
    pub blocked_desktop_versions: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct AccessKeyAccount {
    pub id: String,
    pub name: String,
    pub email: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccessKeyInfo {
    pub start: String,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub scopes: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccessKeyCurrent {
    pub account: AccessKeyAccount,
    pub key: AccessKeyInfo,
    #[serde(default)]
    pub admin_scope: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OauthClient {
    pub client_id: String,
}

#[derive(Deserialize)]
pub struct OauthToken {
    pub access_token: String,
}

#[derive(Deserialize)]
pub struct OauthError {
    pub error: String,
}

#[derive(Deserialize)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub interval: Option<u64>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct OauthAccount {
    pub sub: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub email: String,
}

#[derive(Serialize)]
pub struct IssueAccessKey<'a> {
    pub name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaces: Option<&'a str>,
}

#[derive(Deserialize)]
pub struct IssuedAccessKey {
    pub id: String,
    pub code: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReportCreated {
    pub report_id: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct ApiErrorDetails {
    #[serde(default)]
    pub scope: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct ApiErrorBody {
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub details: ApiErrorDetails,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct TelemetryRejected {
    pub seq: i64,
    pub reason: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct TelemetryAccepted {
    pub accepted: u32,
    #[serde(default)]
    pub rejected: Vec<TelemetryRejected>,
}

pub fn version(client: &Client, base_url: &str) -> RequestBuilder {
    client
        .get(format!("{base_url}/api/version"))
        .header(ACCEPT, JSON)
}

pub fn access_key_current(
    client: &Client,
    base_url: &str,
    authorization: HeaderValue,
) -> RequestBuilder {
    client
        .get(format!("{base_url}/api/api-keys/info"))
        .header(ACCEPT, JSON)
        .header(AUTHORIZATION, authorization)
}

pub fn oauth_client(client: &Client, base_url: &str, app_id: &str) -> RequestBuilder {
    client
        .get(format!("{base_url}/api/oauth-clients/by-app/{app_id}"))
        .header(ACCEPT, JSON)
}

pub fn oauth_token(client: &Client, base_url: &str, form: &[(&str, &str)]) -> RequestBuilder {
    client
        .post(format!("{base_url}/api/auth/oauth2/token"))
        .header(ACCEPT, JSON)
        .form(form)
}

pub fn device_code(client: &Client, base_url: &str, form: &[(&str, &str)]) -> RequestBuilder {
    client
        .post(format!("{base_url}/api/auth/device/code"))
        .header(ACCEPT, JSON)
        .form(form)
}

pub fn oauth_userinfo(client: &Client, base_url: &str, bearer: HeaderValue) -> RequestBuilder {
    client
        .get(format!("{base_url}/api/auth/oauth2/userinfo"))
        .header(ACCEPT, JSON)
        .header(AUTHORIZATION, bearer)
}

pub fn issue_access_key(
    client: &Client,
    base_url: &str,
    bearer: HeaderValue,
    body: &IssueAccessKey<'_>,
) -> RequestBuilder {
    client
        .post(format!("{base_url}/api/api-keys/issue"))
        .header(ACCEPT, JSON)
        .header(AUTHORIZATION, bearer)
        .json(body)
}

pub fn languages(
    client: &Client,
    base_url: &str,
    lang: &str,
    etag: Option<&str>,
) -> RequestBuilder {
    let request = client
        .get(format!("{base_url}/api/languages/{lang}"))
        .header(ACCEPT, JSON);
    match etag {
        Some(etag) => request.header(IF_NONE_MATCH, etag),
        None => request,
    }
}

pub fn upload_image(
    client: &Client,
    base_url: &str,
    authorization: HeaderValue,
    file: (String, u64, Body),
) -> RequestBuilder {
    let (file_name, len, body) = file;
    let part = Part::stream_with_length(body, len).file_name(file_name);
    client
        .post(format!("{base_url}/api/image"))
        .header(ACCEPT, JSON)
        .header(AUTHORIZATION, authorization)
        .multipart(Form::new().part("files", part))
}

pub fn job_detail(
    client: &Client,
    base_url: &str,
    authorization: HeaderValue,
    id: &str,
) -> RequestBuilder {
    client
        .get(format!("{base_url}/api/v2/jobs/{id}"))
        .header(ACCEPT, JSON)
        .header(AUTHORIZATION, authorization)
}

pub fn result_image(
    client: &Client,
    base_url: &str,
    authorization: HeaderValue,
    image: (&str, &str),
) -> RequestBuilder {
    let (id, filename) = image;
    client
        .get(format!("{base_url}/api/jobs/results/{id}/{filename}"))
        .header(AUTHORIZATION, authorization)
}

pub fn create_report(
    client: &Client,
    base_url: &str,
    authorization: HeaderValue,
    report: (&str, &str, &serde_json::Value),
) -> RequestBuilder {
    let (format, language, body) = report;
    client
        .post(format!("{base_url}/api/reports/{format}"))
        .header(ACCEPT, JSON)
        .header(ACCEPT_LANGUAGE, language)
        .header(AUTHORIZATION, authorization)
        .json(body)
}

pub struct IssueReport {
    pub session_id: String,
    pub fields: Vec<(&'static str, String)>,
    pub file_name: String,
    pub bundle: Vec<u8>,
}

pub fn issue_report(
    client: &Client,
    base_url: &str,
    authorization: HeaderValue,
    report: IssueReport,
) -> RequestBuilder {
    let zip = HeaderMap::from_iter([(CONTENT_TYPE, HeaderValue::from_static("application/zip"))]);
    let part = Part::bytes(report.bundle)
        .file_name(report.file_name)
        .headers(zip);
    let form = report
        .fields
        .into_iter()
        .fold(Form::new(), |form, (name, value)| form.text(name, value))
        .part("bundle", part);
    client
        .post(format!("{base_url}/api/client-diagnostics/issue-reports"))
        .header(ACCEPT, JSON)
        .header(AUTHORIZATION, authorization)
        .header("x-client-session-id", report.session_id)
        .multipart(form)
}

pub fn telemetry_batch(
    client: &Client,
    base_url: &str,
    authorization: HeaderValue,
    batch: (&str, Vec<u8>),
) -> RequestBuilder {
    let (session_id, body) = batch;
    client
        .post(format!("{base_url}/api/client-diagnostics/telemetry"))
        .header(ACCEPT, JSON)
        .header(CONTENT_TYPE, JSON)
        .header(CONTENT_ENCODING, "gzip")
        .header(AUTHORIZATION, authorization)
        .header("x-client-session-id", session_id)
        .body(body)
}
