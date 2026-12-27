use mivia_domain::ids::Timestamp;
use mivia_domain::output::ReportFolder;
use mivia_domain::path::WinPath;
use mivia_ports::ipc::screens::NeedsAttention;
use mivia_ports::ipc::views::FolderView;
use mivia_ports::store::AccountScope;
use mivia_ports::store::intake::MarkerPeer;
use mivia_ports::time::iso_utc;
use rusqlite::{Transaction, params};
use serde::Deserialize;

use crate::codec::report_folder;
use crate::read::{self, Read};
use crate::screens::latest_saved_parts;
use crate::series::{self, Series};

#[derive(Deserialize)]
pub(crate) struct FolderRecord {
    id: i64,
    path: String,
    position: u32,
    active: bool,
    missing: bool,
    quiet_ms: i64,
    report_folder_mode: String,
    report_folder_name: Option<String>,
    report_folder_path: Option<String>,
    waiting_since: Option<Timestamp>,
    marker_conflict: Option<String>,
}

impl FolderRecord {
    fn name(&self) -> String {
        WinPath::parse(&self.path)
            .ok()
            .and_then(|path| path.file_name().map(str::to_owned))
            .unwrap_or_else(|| self.path.clone())
    }

    fn report_target(&self) -> Option<String> {
        let root = WinPath::parse(&self.path).ok()?;
        let name = self.report_folder_name.clone();
        let custom = self.report_folder_path.as_deref();
        match report_folder(&self.report_folder_mode, name, custom).ok()? {
            ReportFolder::BesideSeries => None,
            folder @ (ReportFolder::Subfolder(_) | ReportFolder::Custom(_)) => {
                let target = folder.target(&root, &[]).ok()?;
                Some(target.to_string())
            }
        }
    }

    fn marker(&self) -> Option<MarkerPeer> {
        serde_json::from_str(self.marker_conflict.as_deref()?).ok()
    }

    pub(crate) fn attention(self) -> Option<NeedsAttention> {
        let folder_id = self.id.to_string();
        let folder_name = self.name();
        if self.missing {
            return Some(NeedsAttention::FolderNotFound {
                folder_id,
                folder_name,
                unreachable_since: self.waiting_since.map(iso_utc),
                path: self.path,
            });
        }
        let peer = self.marker().filter(|_| self.active)?;
        Some(NeedsAttention::WatchedElsewhere {
            folder_id,
            folder_name,
            machine: peer.machine,
            user: peer.user,
        })
    }
}

fn folder_view(
    tx: &Transaction<'_>,
    scope: AccountScope,
    folder: FolderRecord,
    open: &[Series],
) -> Read<FolderView> {
    let last_closed = sql!("screens/last_closed_of_folder");
    let last = series::list(tx, last_closed, params![scope.0.0, folder.id])?
        .into_iter()
        .next();
    let latest_report = match &last {
        Some(series) => latest_saved_parts(tx, &[series.id])?.remove(&series.id),
        None => None,
    };
    let open_series = open
        .iter()
        .find(|series| series.folder_id == Some(folder.id))
        .cloned();
    Ok(FolderView {
        id: folder.id.to_string(),
        name: folder.name(),
        report_folder: folder.report_target(),
        path: folder.path,
        position: folder.position,
        paused: !folder.active,
        missing: folder.missing,
        waiting_since: folder
            .waiting_since
            .filter(|_| !folder.missing)
            .map(iso_utc),
        quiet_seconds: u32::try_from(folder.quiet_ms / 1000).unwrap_or(u32::MAX),
        open_series: open_series.map(Into::into),
        last_series: last.map(Into::into),
        latest_report,
    })
}

pub(crate) fn records(tx: &Transaction<'_>, scope: AccountScope) -> Read<Vec<FolderRecord>> {
    read::records(tx, sql!("screens/folder_views"), [scope.0.0])
}

pub(crate) fn views(tx: &Transaction<'_>, scope: AccountScope) -> Read<Vec<FolderView>> {
    let folders = records(tx, scope)?;
    let open = series::list(tx, sql!("history/history_head"), [scope.0.0])?;
    folders
        .into_iter()
        .map(|folder| folder_view(tx, scope, folder, &open))
        .collect()
}
