use std::time::Duration;

use mivia_plugin_host::{Manifest, PackageError, PluginError, Provided};
use mivia_plugin_sdk::Capability;
use mivia_plugin_sdk::v1::{CheckSettingsRequest, Event, EventKind};
use mivia_ports::ipc::error::AppError;
use mivia_ports::ipc::folders::NewFolderInput;
use mivia_ports::ipc::plugins::{FieldInput, FieldProblem, FieldView, FormOutcome, SourceInput};
use tauri::{AppHandle, Manager};

use super::fields::{fill, views};
use super::kept::{self, KeptSource, Settings};
use super::manage::failed;
use super::{UseError, language, release, send_event, using, within};
use crate::shell::cx::Cx;
use crate::shell::{folders, series_actions};

const CHECK_LIMIT: Duration = Duration::from_mins(1);

async fn check(
    app: &AppHandle,
    id: &str,
    request: CheckSettingsRequest,
) -> Result<FormOutcome, AppError> {
    let checked = using(app, id, async |plugin| {
        within(CHECK_LIMIT, plugin.check_settings(request)).await
    })
    .await;
    release(app, id);
    let language = language(app).await;
    let answer = match checked {
        Ok(answer) => answer,
        Err(UseError::Plugin(PluginError::Failed(problem))) => {
            let problem = FieldProblem {
                field: String::new(),
                text: problem.shown(language).to_owned(),
            };
            return Ok(FormOutcome {
                problems: vec![problem],
                ..FormOutcome::default()
            });
        }
        Err(error) => return Err(failed(error)),
    };
    let problems = answer.problems.into_iter().map(|problem| FieldProblem {
        text: problem.text.unwrap_or_default().shown(language).to_owned(),
        field: problem.field,
    });
    Ok(FormOutcome {
        problems: problems.collect(),
        text: answer.text.map(|text| text.shown(language).to_owned()),
        folder_id: None,
    })
}

fn manifest(cx: &Cx, id: &str) -> Result<Manifest, AppError> {
    let installed = cx.plugins.installed().into_iter();
    let mut found = installed.filter(|manifest| manifest.id == id);
    let missing = || failed(PackageError::NotInstalled.into());
    found.next().ok_or_else(missing)
}

fn offer(manifest: Manifest, provider: &str) -> Result<Provided, AppError> {
    let point = Capability::SourceProvide.as_str();
    let mut offers = manifest.provides.into_iter();
    let found = offers.find(|offer| offer.point == point && offer.id == provider);
    found.ok_or_else(|| failed(PackageError::NotInstalled.into()))
}

pub(crate) async fn settings(app: &AppHandle, id: &str) -> Result<Vec<FieldView>, AppError> {
    let fields = manifest(&app.state::<Cx>(), id)?.settings;
    let kept = kept::read(app, id).await.map_err(failed)?;
    let language = language(app).await;
    Ok(views(&fields, &kept.settings, language))
}

pub(crate) async fn save_settings(
    app: &AppHandle,
    id: &str,
    inputs: Vec<FieldInput>,
) -> Result<FormOutcome, AppError> {
    let cx = app.state::<Cx>();
    let fields = manifest(&cx, id)?.settings;
    let mut kept = kept::read(app, id).await.map_err(failed)?;
    fill(&fields, inputs, &mut kept.settings, &cx)?;
    kept.settings
        .values
        .retain(|name, _| fields.iter().any(|field| field.name == *name));
    let request = CheckSettingsRequest {
        provider: String::new(),
        settings: kept::settings(&kept.settings.values),
        secrets: kept.settings.secrets.open_all(),
    };
    let outcome = check(app, id, request).await?;
    if !outcome.problems.is_empty() {
        return Ok(outcome);
    }
    let saved = kept::change(app, id, move |stored| {
        for field in &fields {
            stored.settings.values.remove(&field.name);
            stored
                .settings
                .secrets
                .copy(&kept.settings.secrets, &field.name);
        }
        stored.settings.values.extend(kept.settings.values);
        Ok(())
    });
    saved.await.map_err(failed)?;
    let changed = Event {
        kind: EventKind::OwnSettingsChanged.into(),
        target: None,
    };
    if let Err(error) = send_event(app, id, changed).await {
        tracing::warn!(plugin = id, %error, "plugin.eventMissed");
    }
    cx.plugins.retry_sources(id);
    Ok(outcome)
}

async fn checked_source(
    app: &AppHandle,
    input: SourceInput,
    before: Option<KeptSource>,
) -> Result<(FormOutcome, KeptSource), AppError> {
    let cx = app.state::<Cx>();
    let offer = offer(manifest(&cx, &input.plugin)?, &input.provider)?;
    let mut source = before.unwrap_or_else(|| KeptSource {
        provider: input.provider.clone(),
        settings: Settings::default(),
    });
    fill(&offer.options, input.values, &mut source.settings, &cx)?;
    let request = CheckSettingsRequest {
        provider: input.provider,
        settings: kept::settings(&source.settings.values),
        secrets: source.settings.secrets.open_all(),
    };
    Ok((check(app, &input.plugin, request).await?, source))
}

async fn keep_source(
    app: &AppHandle,
    plugin: &str,
    folder: String,
    source: KeptSource,
) -> Result<(), AppError> {
    let saved = kept::change(app, plugin, move |kept| {
        kept.sources.insert(folder, source);
        Ok(())
    });
    saved.await.map_err(failed)?;
    app.state::<Cx>().plugins.retry_sources(plugin);
    Ok(())
}

pub(crate) async fn add_source(
    app: &AppHandle,
    folder: NewFolderInput,
    input: SourceInput,
) -> Result<FormOutcome, AppError> {
    let plugin = input.plugin.clone();
    let (mut outcome, source) = checked_source(app, input, None).await?;
    if outcome.problems.is_empty() {
        let writable = kept::change(app, &plugin, |_| Ok(())).await;
        writable.map_err(failed)?;
        let id = folders::add(&app.state::<Cx>(), folder).await?;
        let saved = keep_source(app, &plugin, id.clone(), source).await;
        if saved.is_err() {
            series_actions::take_back_folder(&app.state::<Cx>(), &id).await;
        }
        saved?;
        outcome.folder_id = Some(id);
    }
    Ok(outcome)
}

async fn kept_source(app: &AppHandle, plugin: &str, folder: &str) -> Result<KeptSource, AppError> {
    let mut kept = kept::read(app, plugin).await.map_err(failed)?;
    let found = kept.sources.remove(folder);
    found.ok_or_else(|| failed(PackageError::NotInstalled.into()))
}

pub(crate) async fn source(
    app: &AppHandle,
    plugin: &str,
    folder: &str,
) -> Result<Vec<FieldView>, AppError> {
    let kept = kept_source(app, plugin, folder).await?;
    let offer = offer(manifest(&app.state::<Cx>(), plugin)?, &kept.provider)?;
    let language = language(app).await;
    Ok(views(&offer.options, &kept.settings, language))
}

pub(crate) async fn save_source(
    app: &AppHandle,
    plugin: &str,
    folder: String,
    values: Vec<FieldInput>,
) -> Result<FormOutcome, AppError> {
    let before = kept_source(app, plugin, &folder).await?;
    let input = SourceInput {
        plugin: plugin.to_owned(),
        provider: before.provider.clone(),
        values,
    };
    let (outcome, source) = checked_source(app, input, Some(before)).await?;
    if outcome.problems.is_empty() {
        keep_source(app, plugin, folder, source).await?;
    }
    Ok(outcome)
}
