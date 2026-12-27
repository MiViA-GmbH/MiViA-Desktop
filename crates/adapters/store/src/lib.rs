macro_rules! sql {
    ($name:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/sql/",
            $name,
            ".sql"
        ))
    };
}

mod backup;
mod codec;
mod config;
mod errors;
mod export;
mod folders;
mod history;
mod history_lists;
mod history_rows;
mod open;
mod queries;
mod read;
mod readers;
mod screens;
mod series;
mod sql;
mod tx;
mod writer;

#[cfg(test)]
mod history_gate_tests;
#[cfg(test)]
mod internal_tests;

pub use backup::{
    DailyBackup, RestoreError, backup_series, daily_backup_name, expired_daily_backups,
    newest_backup, prune_daily, quarantine_corrupt, restore_backup, verify_backup,
};
pub use config::StoreConfig;
pub use open::{OpenError, SCHEMA_MAJOR};
pub use writer::{Health, SqliteStore};
