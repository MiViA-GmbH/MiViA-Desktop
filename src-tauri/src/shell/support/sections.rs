use mivia_diagnostics::{Redactor, reference};
use mivia_domain::ids::Timestamp;
use mivia_os::SystemClock;
use mivia_ports::clock::Clock;
use mivia_ports::ipc::update::UpdateChannel;
use mivia_ports::queries::Queries;
use mivia_ports::server::ProblemReportForm;
use mivia_ports::time::iso_utc;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::{Map, Value, json};

use super::DEFAULT_CONTACT;
use crate::shell::cx::{Ready, Services};
use crate::shell::setup::language;

const UNRESERVED_ONLY: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

fn system(ready: &Ready) -> Value {
    json!({
        "os": "Windows",
        "arch": std::env::consts::ARCH,
        "locale": mivia_os::user_locale_name(),
        "timeZone": SystemClock.time_zone(),
        "appVersion": ready.services.version,
    })
}

async fn settings(ready: &Ready, redactor: &Redactor, channel: UpdateChannel) -> Value {
    let services = &ready.services;
    let host = services.origin.0.trim_start_matches("https://");
    let policies: Vec<Value> = services
        .policy_rows
        .iter()
        .map(|row| {
            json!({
                "name": row.name,
                "value": row.value.as_deref().map(|value| redactor.path(value)),
                "source": row.source,
            })
        })
        .collect();
    json!({
        "serverHost": redactor.text(host),
        "language": language(ready).await,
        "updateChannel": channel,
        "verbose": false,
        "policies": policies,
    })
}

async fn queue(ready: &Ready, redactor: &Redactor) -> Value {
    let folders = ready.store.list_folders(ready.scope).await.ok();
    let folders: Vec<Value> = folders
        .map(|view| view.folders)
        .unwrap_or_default()
        .iter()
        .map(|folder| {
            json!({
                "path": redactor.path(&folder.path),
                "paused": folder.paused,
                "missing": folder.missing,
                "open": folder.open_series.as_ref().map(|series| &series.counts),
                "last": folder.last_series.as_ref().map(|series| &series.counts),
            })
        })
        .collect();
    let holds = ready.store.list_holds(ready.scope).await.ok();
    json!({
        "folders": folders,
        "holds": holds.map(|view| view.holds),
    })
}

pub(super) struct Facts {
    pub(super) from: Timestamp,
    pub(super) to: Timestamp,
    pub(super) channel: UpdateChannel,
    pub(super) dropped_log_lines: usize,
}

pub(super) async fn collect(
    ready: &Ready,
    redactor: &Redactor,
    channel: UpdateChannel,
) -> Vec<(&'static str, Value)> {
    vec![
        ("system.json", system(ready)),
        ("settings.json", settings(ready, redactor, channel).await),
        ("queue.json", queue(ready, redactor).await),
    ]
}

pub(super) fn manifest(
    form: &ProblemReportForm,
    facts: &Facts,
    names_included: bool,
) -> Map<String, Value> {
    let value = json!({
        "schema": 1,
        "reportId": form.report_id,
        "machineId": form.machine_id,
        "installId": form.install_id,
        "createdAt": iso_utc(facts.to),
        "trigger": form.trigger,
        "signature": form.signature,
        "appVersion": form.app_version,
        "updateChannel": facts.channel,
        "installScope": "user",
        "range": { "from": iso_utc(facts.from), "to": iso_utc(facts.to) },
        "namesIncluded": names_included,
        "logDropped": facts.dropped_log_lines,
    });
    match value {
        Value::Object(map) => map,
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Array(_) => {
            Map::new()
        }
    }
}

fn encode(text: &str) -> impl std::fmt::Display {
    utf8_percent_encode(text, UNRESERVED_ONLY)
}

pub(super) fn mailto(contact: &str, id: &str, services: &Services) -> String {
    let address = contact.strip_prefix("mailto:").unwrap_or(contact);
    let address = if address.contains("://") || !address.contains('@') {
        DEFAULT_CONTACT
    } else {
        address
    };
    let subject = format!("MiViA Desktop problem {}", reference(id));
    let body = format!(
        "Report ID: {id}\r\nApp version: {}\r\nSession: {}\r\n\r\n\
         Please attach the file MiViA-report-{id}.zip from your Downloads folder.\r\n\
         The file is not encrypted.",
        services.version, services.diagnostics.session_id
    );
    format!(
        "mailto:{address}?subject={}&body={}",
        encode(&subject),
        encode(&body)
    )
}
