use std::sync::Arc;

use mivia_diagnostics::{Bundle, BundleSpec, Covered, Redactor, build, preview, report_key};
use mivia_domain::ids::{HOUR_MS, Timestamp};
use mivia_domain::update::Channel;
use mivia_ports::ipc::error::AppError;
use mivia_ports::ipc::support::{ProblemReportInput, ProblemReportPreview, ReportRange};
use mivia_ports::ipc::update::UpdateChannel;
use serde_json::{Map, Value};
use uuid::Uuid;

use super::sections::Facts;
use super::{Draft, dialog, form, internal, sections};
use crate::shell::cx::{Cx, Services, now};

fn since(range: ReportRange, to: Timestamp) -> Timestamp {
    let ms = match range {
        ReportRange::Session => i64::try_from(mivia_os::process_age_ms()).unwrap_or_default(),
        ReportRange::ThreeDays => 3 * 24 * HOUR_MS,
        ReportRange::FourteenDays => 14 * 24 * HOUR_MS,
    };
    to.plus_ms(-ms)
}

fn channel(cx: &Cx, services: &Services) -> UpdateChannel {
    if let Some(updates) = cx.updates.get() {
        return updates.view().channel;
    }
    match Channel::of_version(&services.version) {
        Channel::Beta => UpdateChannel::Beta,
        Channel::Stable => UpdateChannel::Stable,
    }
}

struct Contents {
    manifest: Map<String, Value>,
    sections: Vec<(&'static str, Value)>,
}

async fn bundle(
    services: &Services,
    redactor: Redactor,
    from: Timestamp,
    contents: Contents,
) -> Result<Bundle, AppError> {
    const SITE: &str = "prepare_problem_report";
    let tail = services.logging.tail();
    let logs = services.data_dir.join("logs");
    tokio::task::spawn_blocking(move || {
        let spec = BundleSpec {
            logs_dir: &logs,
            since_ms: from.0,
            manifest: contents.manifest,
            sections: contents.sections,
            tail,
        };
        build(spec, &redactor)
    })
    .await
    .map_err(|error| internal(&error, SITE))?
    .map_err(|error| internal(&error, SITE))
}

pub(crate) async fn prepare(
    cx: &Cx,
    input: ProblemReportInput,
) -> Result<ProblemReportPreview, AppError> {
    const SITE: &str = "prepare_problem_report";
    let ready = cx.ready().await;
    let services = Arc::clone(&ready.services);
    dialog(&ready, SITE)?;
    let id = Uuid::now_v7().to_string();
    let include_names = input.include_names;
    let to = now();
    let facts = Facts {
        from: since(input.range, to),
        to,
        channel: channel(cx, &services),
        dropped_log_lines: services.logging.dropped_lines(),
    };
    let redactor = Redactor::new(report_key(), &form::known(&ready).await, include_names)
        .map_err(|error| internal(&error, SITE))?;
    let form = form::form(&ready, input, &redactor, &id);
    let contents = Contents {
        sections: sections::collect(&ready, &redactor, facts.channel).await,
        manifest: sections::manifest(&form, &facts, include_names),
    };
    let built = bundle(&services, redactor, facts.from, contents).await?;
    let covered = Covered {
        report_id: &id,
        install_id: &services.diagnostics.install_id,
        from_ms: facts.from.0,
        to_ms: facts.to.0,
    };
    let preview = preview(&built, &covered);
    tracing::info!(report_id = %id, bytes = built.bytes.len(), truncated = built.truncated, "bundle.built");
    *cx.report_draft.lock() = Some(Draft {
        form,
        bundle: built.bytes,
        names: include_names,
    });
    Ok(preview)
}
