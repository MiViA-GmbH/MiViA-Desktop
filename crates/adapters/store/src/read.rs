use mivia_ports::store::TxError;
use rusqlite::types::FromSql;
use rusqlite::{Params, Transaction};
use serde::de::DeserializeOwned;

use crate::errors::record_error;

pub(crate) type Read<T> = serde_rusqlite::Result<T>;

pub(crate) fn records<T: DeserializeOwned>(
    tx: &Transaction<'_>,
    query: &str,
    values: impl Params,
) -> Read<Vec<T>> {
    let mut statement = tx.prepare_cached(query)?;
    serde_rusqlite::from_rows(statement.query(values)?).collect()
}

pub(crate) fn record<T: DeserializeOwned>(
    tx: &Transaction<'_>,
    query: &str,
    values: impl Params,
) -> Read<Option<T>> {
    Ok(records(tx, query, values)?.into_iter().next())
}

pub(crate) fn column<T: FromSql>(
    tx: &Transaction<'_>,
    query: &str,
    values: impl Params,
) -> Read<Vec<T>> {
    let mut statement = tx.prepare_cached(query)?;
    let values = statement.query_map(values, |row| row.get(0))?;
    Ok(values.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn value<T: FromSql>(
    tx: &Transaction<'_>,
    query: &str,
    values: impl Params,
) -> Read<Option<T>> {
    Ok(column(tx, query, values)?.into_iter().next())
}

pub(crate) trait ReadResult<T> {
    fn tx(self) -> Result<T, TxError>;
}

impl<T> ReadResult<T> for Read<T> {
    fn tx(self) -> Result<T, TxError> {
        self.map_err(|error| record_error(&error))
    }
}
