use mivia_ports::store::TxError;
use rusqlite::types::FromSql;
use rusqlite::{Params, Row};
use serde::de::DeserializeOwned;

use super::SqlTx;
use crate::errors::SqlResult;
use crate::read::{self, ReadResult};

impl SqlTx<'_> {
    pub(super) fn records<T: DeserializeOwned>(
        &self,
        query: &str,
        values: impl Params,
    ) -> Result<Vec<T>, TxError> {
        read::records(self.tx, query, values).tx()
    }

    pub(super) fn first_record<T: DeserializeOwned>(
        &self,
        query: &str,
        values: impl Params,
    ) -> Result<T, TxError> {
        read::record(self.tx, query, values)
            .tx()?
            .ok_or(TxError::NotFound)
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
        read::column(self.tx, query, values).tx()
    }

    pub(super) fn value<T: FromSql>(
        &self,
        query: &str,
        values: impl Params,
    ) -> Result<Option<T>, TxError> {
        read::value(self.tx, query, values).tx()
    }

    pub(super) fn run(&self, query: &str, values: impl Params) -> Result<(), TxError> {
        self.changed_rows(query, values).map(drop)
    }

    pub(super) fn changed_rows(&self, query: &str, values: impl Params) -> Result<usize, TxError> {
        self.tx
            .prepare_cached(query)
            .and_then(|mut statement| statement.execute(values))
            .tx()
    }
}
