use mivia_domain::ids::{FolderId, Timestamp};
use mivia_domain::output::ProbeResult;
use mivia_domain::path::WinPath;
use mivia_ports::ipc::change::Change;
use mivia_ports::store::intake::{FolderChange, FolderRow, MarkerPeer};
use mivia_ports::store::{FolderRepo, NewFolder, TxError};
use rusqlite::params;
use serde::Deserialize;

use super::SqlTx;
use crate::codec::{
    known_code, label_rule, parse_label_rule, parse_path, report_folder, report_folder_columns,
};
use crate::errors::SqlResult;

#[derive(Deserialize)]
struct FolderRecord {
    id: FolderId,
    path: WinPath,
    active: bool,
    quiet_ms: i64,
    label_rule: String,
    missing_since: Option<Timestamp>,
    waiting_since: Option<Timestamp>,
    report_folder_mode: String,
    report_folder_name: Option<String>,
    report_folder_path: Option<String>,
    #[serde(deserialize_with = "known_code")]
    probe_result: Option<ProbeResult>,
    marker_conflict: Option<String>,
    marker_dismissed: String,
}

impl FolderRecord {
    fn into_row(self) -> Result<FolderRow, TxError> {
        let conflict = self.marker_conflict.as_deref();
        Ok(FolderRow {
            id: self.id,
            path: self.path,
            active: self.active,
            quiet_ms: self.quiet_ms,
            label_rule: parse_label_rule(&self.label_rule)?,
            missing_since: self.missing_since,
            waiting_since: self.waiting_since,
            report_folder: report_folder(
                &self.report_folder_mode,
                self.report_folder_name,
                self.report_folder_path.as_deref(),
            )?,
            probe: self.probe_result,
            marker_conflict: conflict.and_then(|json| serde_json::from_str(json).ok()),
            marker_dismissed: serde_json::from_str(&self.marker_dismissed).unwrap_or_default(),
        })
    }
}

impl SqlTx<'_> {
    fn insert_folder_choices(&self, folder: i64, add: &NewFolder) -> Result<(), TxError> {
        let mut insert = self.tx.prepare_cached(sql!("folders/insert_choice")).tx()?;
        for (position, choice) in add.model_choices.iter().enumerate() {
            insert
                .execute(params![
                    folder,
                    choice.key(),
                    choice.model_id,
                    choice.customization_id,
                    i64::try_from(position).unwrap_or(i64::MAX)
                ])
                .tx()?;
        }
        Ok(())
    }

    fn rebase_folder(&self, id: FolderId, to: &WinPath) -> Result<(), TxError> {
        let from = self.get_folder(id)?.path.to_string();
        let to = to.to_string();
        let length = i64::try_from(from.len()).unwrap_or(i64::MAX);
        self.run(
            "UPDATE ledger_path SET path = ?2 || substr(path, ?3 + 1) WHERE folder_id = ?1",
            params![id.0, to, length],
        )?;
        self.run(
            sql!("folders/rebase_images"),
            params![id.0, to, length, from],
        )?;
        Ok(())
    }

    fn relocate(&mut self, id: FolderId, to: &WinPath) -> Result<(), TxError> {
        self.rebase_folder(id, to)?;
        self.run(
            sql!("folders/move_folder"),
            params![id.0, self.account(), to.to_string(), to.key()],
        )?;
        self.record(Change::Folder { id: id.to_string() });
        Ok(())
    }

    fn set_probe(&mut self, id: FolderId, result: ProbeResult) -> Result<(), TxError> {
        self.run(
            "UPDATE watched_folder SET probe_result = ?3 WHERE id = ?1 AND account_id = ?2",
            params![id.0, self.account(), result.into_str()],
        )?;
        self.record(Change::Folder { id: id.to_string() });
        Ok(())
    }

    fn set_marker(&mut self, id: FolderId, peer: Option<&MarkerPeer>) -> Result<(), TxError> {
        let json = peer.and_then(|peer| serde_json::to_string(peer).ok());
        self.run(
            "UPDATE watched_folder SET marker_conflict = ?3 WHERE id = ?1 AND account_id = ?2",
            params![id.0, self.account(), json],
        )?;
        self.record(Change::Folder { id: id.to_string() });
        Ok(())
    }

    fn dismiss_marker(&mut self, id: FolderId) -> Result<(), TxError> {
        let row = self.get_folder(id)?;
        let Some(peer) = row.marker_conflict else {
            return Ok(());
        };
        let mut dismissed = row.marker_dismissed;
        dismissed.push(peer.marker_id);
        let json = serde_json::to_string(&dismissed).map_err(|_| TxError::Conflict)?;
        self.run(
            sql!("folders/dismiss_marker"),
            params![id.0, self.account(), json],
        )?;
        self.record(Change::Folder { id: id.to_string() });
        Ok(())
    }

    fn get_folder(&self, id: FolderId) -> Result<FolderRow, TxError> {
        self.first_record::<FolderRecord>(sql!("folders/folder_by_id"), [self.account(), id.0])?
            .into_row()
    }
}

impl FolderRepo for SqlTx<'_> {
    fn add(&mut self, folder: &NewFolder) -> Result<FolderId, TxError> {
        let (mode, name, custom) = report_folder_columns(&folder.report_folder);
        let id: i64 = self
            .tx
            .prepare_cached(sql!("folders/insert_folder"))
            .and_then(|mut statement| {
                statement.query_row(
                    params![
                        self.account(),
                        folder.path.to_string(),
                        folder.path.key(),
                        folder.position,
                        folder.quiet_period_ms,
                        label_rule(folder.label_rule),
                        folder.report_settings_json,
                        mode,
                        name,
                        custom
                    ],
                    |row| row.get(0),
                )
            })
            .tx()?;
        self.insert_folder_choices(id, folder)?;
        self.record(Change::Folder { id: id.to_string() });
        Ok(FolderId(id))
    }

    fn get(&mut self, id: FolderId) -> Result<FolderRow, TxError> {
        self.get_folder(id)
    }

    fn list(&mut self) -> Result<Vec<FolderRow>, TxError> {
        self.records(sql!("folders/folder_rows"), [self.account()])?
            .into_iter()
            .map(FolderRecord::into_row)
            .collect()
    }

    fn every_path(&mut self) -> Result<Vec<WinPath>, TxError> {
        let texts: Vec<String> = self.column(
            "SELECT path FROM watched_folder WHERE removed_at IS NULL",
            [],
        )?;
        texts.iter().map(|text| parse_path(text)).collect()
    }

    fn update(&mut self, id: FolderId, change: &FolderChange) -> Result<(), TxError> {
        let (query, value) = match change {
            FolderChange::Active(active) => (
                "UPDATE watched_folder SET active = ?3 WHERE id = ?1 AND account_id = ?2",
                Some(i64::from(*active)),
            ),
            FolderChange::Missing(since) => (sql!("folders/set_missing"), since.map(|at| at.0)),
            FolderChange::Waiting(since) => (sql!("folders/set_waiting"), since.map(|at| at.0)),
            FolderChange::Removed(at) => (sql!("folders/remove"), Some(at.0)),
            FolderChange::Probe(result) => return self.set_probe(id, *result),
            FolderChange::Marker(peer) => return self.set_marker(id, peer.as_ref()),
            FolderChange::DismissMarker => return self.dismiss_marker(id),
            FolderChange::Relocated(path) => return self.relocate(id, path),
        };
        if self.changed_rows(query, params![id.0, self.account(), value])? == 0 {
            return Err(TxError::NotFound);
        }
        self.record(Change::Folder { id: id.to_string() });
        Ok(())
    }
}
