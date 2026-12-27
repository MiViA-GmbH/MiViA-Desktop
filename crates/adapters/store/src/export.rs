use mivia_domain::ids::Timestamp;
use mivia_ports::export::{Cell, ExportRequest, ExportSelection, ExportSink, ExportTable};
use mivia_ports::store::{AccountScope, StoreError};
use rusqlite::{Connection, Row, Transaction};
use serde::Deserialize;

use crate::history::filtered_ids;
use crate::read::{self, Read};

type Fail = Box<dyn std::error::Error + Send + Sync>;

fn text(row: &Row<'_>, at: usize) -> rusqlite::Result<Cell> {
    row.get::<_, Option<String>>(at).map(Cell::from)
}

fn number(row: &Row<'_>, at: usize) -> rusqlite::Result<Cell> {
    row.get::<_, Option<i64>>(at).map(Cell::from)
}

fn time(row: &Row<'_>, at: usize) -> rusqlite::Result<Cell> {
    Ok(row
        .get::<_, Option<i64>>(at)?
        .map_or(Cell::Empty, |ms| Cell::Time(Timestamp(ms))))
}

fn cells(row: &Row<'_>, kinds: &[u8]) -> rusqlite::Result<Vec<Cell>> {
    kinds
        .iter()
        .enumerate()
        .map(|(at, kind)| match kind {
            b'n' => number(row, at),
            b't' => time(row, at),
            _ => text(row, at),
        })
        .collect()
}

struct Writer<'a> {
    tx: &'a Transaction<'a>,
    sink: &'a mut dyn ExportSink,
    account: [Cell; 4],
}

impl Writer<'_> {
    fn emit(&mut self, table: ExportTable, cells: Vec<Cell>) -> Result<(), Fail> {
        self.sink
            .row(table, cells)
            .map_err(|error| format!("export sink {error:?}").into())
    }

    fn series(&mut self, batch: i64, scope: AccountScope) -> Result<(), Fail> {
        let head = self
            .tx
            .query_row(sql!("export/series"), [batch, scope.0.0], |row| {
                cells(row, b"nssstts")
            })?;
        let rows = self
            .tx
            .prepare_cached(sql!("export/images"))?
            .query_map([batch], |row| cells(row, b"ssntsssnssssssssssntnttsss"))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for images in rows {
            let mut line = self.account.to_vec();
            line.extend(head.iter().cloned());
            line.extend(images);
            self.emit(ExportTable::Images, line)?;
        }
        self.reports(sql!("export/series_reports"), batch)?;
        self.events(sql!("export/series_events"), batch)
    }

    fn reports(&mut self, query: &str, key: i64) -> Result<(), Fail> {
        let rows = self
            .tx
            .prepare_cached(query)?
            .query_map([key], |row| cells(row, b"nsssnsssnnnssssnnttsssnsntss"))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter()
            .try_for_each(|line| self.emit(ExportTable::Reports, line))
    }

    fn events(&mut self, query: &str, key: i64) -> Result<(), Fail> {
        let account = self.account.first().cloned().unwrap_or(Cell::Empty);
        let rows = self
            .tx
            .prepare_cached(query)?
            .query_map([key], |row| cells(row, b"ntssnnnssss"))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for mut line in rows {
            line.insert(4, account.clone());
            self.emit(ExportTable::Changes, line)?;
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct ExportedSeries {
    id: i64,
    deleted: bool,
}

fn exported_series(
    tx: &Transaction<'_>,
    scope: AccountScope,
    request: &ExportRequest,
) -> Read<Vec<ExportedSeries>> {
    let live = |ids: Vec<i64>| {
        let series = ids.into_iter();
        series
            .map(|id| ExportedSeries { id, deleted: false })
            .collect()
    };
    match &request.selection {
        ExportSelection::All => read::records(tx, sql!("export/all_series"), [scope.0.0]),
        ExportSelection::Series(id) => Ok(live(vec![id.0])),
        ExportSelection::Filtered(filter) => filtered_ids(tx, scope, filter).map(live),
    }
}

pub(crate) fn export(
    conn: &mut Connection,
    scope: AccountScope,
    request: &ExportRequest,
    sink: &mut dyn ExportSink,
) -> Result<(), Fail> {
    let tx = conn.transaction()?;
    let (name, server): (String, String) = tx.query_row(
        "SELECT display_name, server_url FROM account WHERE id = ?1",
        [scope.0.0],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let series = exported_series(&tx, scope, request)?;
    let mut writer = Writer {
        tx: &tx,
        sink,
        account: [
            Cell::Text(name),
            Cell::Text(server),
            Cell::Text(request.install_id.clone()),
            Cell::Text(request.computer_name.clone()),
        ],
    };
    for ExportedSeries { id, deleted } in series {
        if deleted {
            writer.events(sql!("export/series_events"), id)?;
        } else {
            writer.series(id, scope)?;
        }
    }
    if request.selection == ExportSelection::All {
        writer.reports(sql!("export/custom_reports"), scope.0.0)?;
        writer.events(sql!("export/account_events"), scope.0.0)?;
    }
    drop(writer);
    tx.commit()?;
    Ok(())
}

pub(crate) fn failure(error: &Fail) -> StoreError {
    StoreError::Sql(error.to_string())
}
