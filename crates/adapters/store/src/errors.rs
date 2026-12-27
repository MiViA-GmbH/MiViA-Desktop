use mivia_ports::store::{StoreError, TxError};
use rusqlite::ErrorCode;

fn tx_error(error: &rusqlite::Error) -> TxError {
    let code = error.sqlite_error_code();
    if matches!(error, rusqlite::Error::QueryReturnedNoRows) {
        return TxError::NotFound;
    }
    if code == Some(ErrorCode::DiskFull) {
        return TxError::DiskFull;
    }
    if code == Some(ErrorCode::ConstraintViolation) {
        return TxError::Conflict;
    }
    if let Some(column) = unreadable_column(error) {
        return TxError::Corrupt(format!("column {column}"));
    }
    TxError::Sql(error.to_string())
}

fn unreadable_column(error: &rusqlite::Error) -> Option<String> {
    use rusqlite::Error as E;
    if let E::InvalidColumnType(_, name, _) = error {
        return Some(name.clone());
    }
    if let E::FromSqlConversionFailure(index, ..)
    | E::IntegralValueOutOfRange(index, _)
    | E::Utf8Error(index, _) = error
    {
        return Some(index.to_string());
    }
    None
}

fn store_error(error: &rusqlite::Error) -> StoreError {
    if error.sqlite_error_code() == Some(ErrorCode::DiskFull) {
        StoreError::DiskFull
    } else {
        StoreError::Sql(error.to_string())
    }
}

pub(crate) trait SqlResult<T> {
    fn tx(self) -> Result<T, TxError>;
    fn store(self) -> Result<T, StoreError>;
}

impl<T> SqlResult<T> for rusqlite::Result<T> {
    fn tx(self) -> Result<T, TxError> {
        self.map_err(|error| tx_error(&error))
    }

    fn store(self) -> Result<T, StoreError> {
        self.map_err(|error| store_error(&error))
    }
}

impl<T> SqlResult<T> for serde_rusqlite::Result<T> {
    fn tx(self) -> Result<T, TxError> {
        self.map_err(|error| record_error(&error))
    }

    fn store(self) -> Result<T, StoreError> {
        self.map_err(|error| read_error(&error))
    }
}

fn record_error(error: &serde_rusqlite::Error) -> TxError {
    if let serde_rusqlite::Error::Rusqlite(error) = error {
        return tx_error(error);
    }
    if let serde_rusqlite::Error::Deserialization {
        column: Some(column),
        ..
    } = error
    {
        return TxError::Corrupt(format!("column {column}"));
    }
    TxError::Sql(error.to_string())
}

fn read_error(error: &serde_rusqlite::Error) -> StoreError {
    match record_error(error) {
        TxError::DiskFull => StoreError::DiskFull,
        TxError::Corrupt(problem) => StoreError::Tx(TxError::Corrupt(problem)),
        TxError::NotFound | TxError::Illegal(_) | TxError::Conflict | TxError::Sql(_) => {
            StoreError::Sql(error.to_string())
        }
    }
}

pub(crate) fn call_error(error: tokio_rusqlite::Error<StoreError>) -> StoreError {
    if let tokio_rusqlite::Error::Error(inner) = error {
        inner
    } else {
        StoreError::Unavailable
    }
}
