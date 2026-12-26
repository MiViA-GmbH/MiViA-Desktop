use mivia_ports::store::TxError;
use rusqlite::types::FromSql;
use rusqlite::{Params, Row};
use serde::de::DeserializeOwned;

use super::SqlTx;
use crate::errors::{SqlResult, record_error};

impl SqlTx<'_> {
    pub(super) fn records<T: DeserializeOwned>(
        &self,
        query: &str,
        values: impl Params,
    ) -> Result<Vec<T>, TxError> {
        let mut statement = self.tx.prepare_cached(query).tx()?;
        let rows = statement.query(values).tx()?;
        serde_rusqlite::from_rows(rows)
            .collect::<serde_rusqlite::Result<_>>()
            .map_err(|error| record_error(&error))
    }

    pub(super) fn first_record<T: DeserializeOwned>(
        &self,
        query: &str,
        values: impl Params,
    ) -> Result<T, TxError> {
        let first = self.records(query, values)?.into_iter().next();
        first.ok_or(TxError::NotFound)
    }

    pub(super) fn rows<T>(
        &self,
        query: &str,
        values: impl Params,
        map: fn(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Vec<T>, TxError> {
        let mut statement = self.tx.prepare_cached(query).tx()?;
        statement
            .query_map(values, map)
            .and_then(Iterator::collect)
            .tx()
    }

    pub(super) fn column<T: FromSql>(
        &self,
        query: &str,
        values: impl Params,
    ) -> Result<Vec<T>, TxError> {
        self.rows(query, values, |row| row.get(0))
    }

    pub(super) fn value<T: FromSql>(
        &self,
        query: &str,
        values: impl Params,
    ) -> Result<Option<T>, TxError> {
        Ok(self.column(query, values)?.into_iter().next())
    }

    pub(super) fn run(&self, query: &str, values: impl Params) -> Result<(), TxError> {
        self.tx
            .prepare_cached(query)
            .and_then(|mut statement| statement.execute(values))
            .tx()
            .map(drop)
    }
}
