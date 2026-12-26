use mivia_ports::ipc::change::StoreChanged;
use mivia_ports::ipc::screens::LocaleView;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::{Builder, Commands, ErrorHandlingMode, Event, collect_commands, collect_events};

use crate::commands::{
    actions, history, network, plugins, preview, privacy, queries, setup, support, update,
};

#[derive(Clone, Debug, Serialize, Deserialize, Type, Event)]
pub(crate) struct StoreChangedEvent(pub(crate) StoreChanged);

#[derive(Clone, Debug, Serialize, Deserialize, Type, Event)]
pub(crate) struct LanguageChanged(pub(crate) LocaleView);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum Route {
    Overview,
    ProblemReport,
    Updates,
    Plugins,
    Folder { id: String },
    Series { id: String },
    Image { series_id: String, item_id: String },
}

#[derive(Clone, Debug, Serialize, Deserialize, Type, Event)]
pub(crate) struct Navigate {
    pub(crate) route: Route,
}

#[derive(Clone, Debug, Serialize, Deserialize, Type, Event)]
pub(crate) struct QuitRequested;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Type, Event)]
pub(crate) struct DropHover(pub(crate) bool);

#[derive(Clone, Debug, Serialize, Deserialize, Type, Event)]
pub(crate) struct UpdateNotice {
    pub(crate) version: String,
    pub(crate) ready: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Type, Event)]
pub(crate) struct UpdateChanged;

#[derive(Clone, Debug, Serialize, Deserialize, Type, Event)]
pub(crate) struct PluginsChanged;

#[derive(Clone, Debug, Serialize, Deserialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SignInCode {
    pub(crate) user_code: String,
}

macro_rules! app_commands {
    () => {
        collect_commands![
            queries::get_locale,
            queries::get_account,
            queries::list_folders,
            queries::list_holds,
            queries::list_needs_attention,
            history::list_history,
            queries::get_batch,
            queries::list_batch_items,
            queries::list_series_reports,
            queries::get_one_off,
            queries::get_remaining_uploads,
            actions::ui_ready,
            actions::set_language,
            actions::finish_series,
            actions::pause_folder,
            actions::resume_folder,
            actions::check_folder_again,
            actions::dismiss_watched_elsewhere,
            actions::clear_series_attention,
            actions::try_again_report_part,
            actions::check_connection_now,
            actions::open_target,
            setup::get_setup,
            setup::get_catalogue,
            setup::get_integration,
            setup::save_setup,
            setup::pick_setup_folder,
            setup::connect_access_key,
            setup::start_browser_sign_in,
            setup::start_code_sign_in,
            setup::cancel_sign_in,
            setup::import_legacy_key,
            setup::close_legacy_app,
            setup::complete_setup,
            setup::quit_app,
            setup::pick_folder,
            setup::add_folder,
            setup::relocate_folder,
            setup::switch_account,
            setup::sign_out,
            setup::set_integration,
            actions::confirm_one_off,
            actions::discard_one_off,
            actions::add_images,
            history::list_custom_reports,
            history::list_batch_events,
            history::get_custom_report_draft,
            history::create_custom_report,
            history::rename_series,
            history::delete_history,
            history::update_report,
            history::keep_report,
            history::move_report_to_replaced,
            history::restore_report,
            history::export_history,
            history::list_backups,
            history::set_backup_folder,
            history::restore_backup,
            support::get_support,
            support::claim_report_offer,
            support::prepare_problem_report,
            support::read_problem_report_file,
            support::send_problem_report,
            support::save_problem_report,
            support::list_pending_reports,
            support::cancel_pending_report,
            support::delete_local_logs,
            privacy::get_privacy,
            privacy::set_telemetry,
            privacy::list_sent_telemetry,
            privacy::note_privacy_viewed,
            network::get_network,
            network::get_network_details,
            network::set_proxy_setting,
            update::get_update,
            update::check_for_updates,
            update::install_update,
            update::set_update_settings,
            update::mark_update_seen,
            preview::get_preview,
            preview::get_preview_results,
            preview::close_preview,
            preview::note_preview,
            plugins::list_plugins,
            plugins::pick_plugin,
            plugins::install_plugin,
            plugins::remove_plugin,
            plugins::open_plugin,
            plugins::run_plugin_command,
            plugins::get_plugin_settings,
            plugins::save_plugin_settings,
            plugins::add_plugin_source,
            plugins::get_plugin_source,
            plugins::save_plugin_source,
        ]
    };
}

fn commands() -> Commands<tauri::Wry> {
    app_commands!()
}

pub(crate) fn builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .commands(commands())
        .events(collect_events![
            StoreChangedEvent,
            LanguageChanged,
            Navigate,
            QuitRequested,
            DropHover,
            UpdateNotice,
            UpdateChanged,
            PluginsChanged,
            SignInCode
        ])
        .error_handling(ErrorHandlingMode::Throw)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    const BINDINGS: &str = "../ui/src/shared/ipc/bindings.ts";

    fn commands() -> Vec<&'static str> {
        include_str!("../../build.rs")
            .lines()
            .filter_map(|line| line.trim().strip_prefix('"')?.strip_suffix("\","))
            .collect()
    }

    #[test]
    fn bindings_capability_and_manifest_list_the_same_commands() {
        let dir = tempfile::tempdir().unwrap();
        let fresh = dir.path().join("bindings.ts");
        super::builder()
            .export(specta_typescript::Typescript::default(), &fresh)
            .unwrap();
        let exported = std::fs::read_to_string(&fresh).unwrap();
        if std::env::var_os("UPDATE_BINDINGS").is_some() {
            std::fs::write(Path::new(BINDINGS), &exported).unwrap();
        }
        let committed = std::fs::read_to_string(BINDINGS).unwrap_or_default();
        assert!(
            committed == exported,
            "bindings.ts is stale, run UPDATE_BINDINGS=1 cargo test -p mivia-desktop bindings"
        );
        let capability = std::fs::read_to_string("capabilities/main.json").unwrap();
        let commands = commands();
        assert_eq!(exported.matches("__TAURI_INVOKE<").count(), commands.len());
        for command in commands {
            assert!(
                exported.contains(&format!("(\"{command}\"")),
                "{command} not exported"
            );
            let permission = format!("\"allow-{}\"", command.replace('_', "-"));
            assert!(capability.contains(&permission), "{permission} missing");
        }
    }
}
