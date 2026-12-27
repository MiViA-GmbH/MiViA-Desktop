use std::sync::Arc;

use mivia_ports::store::telemetry::{NewTelemetryRow, TelemetryRepo, TelemetryRow};
use mivia_ports::store::{StoreExt, TxError};
use mivia_store::{SqliteStore, StoreConfig};
use mivia_testkit::observer::RecordingObserver;
use tempfile::TempDir;

pub(crate) struct Database {
    pub(crate) store: SqliteStore,
    observer: Arc<RecordingObserver>,
    _dir: TempDir,
}

pub(crate) fn row(session: &str, at: i64, payload: &str) -> NewTelemetryRow {
    NewTelemetryRow {
        session_id: session.to_owned(),
        account_id: None,
        recorded_at: at,
        name: "ui.view".to_owned(),
        category: "usage".to_owned(),
        interaction: true,
        payload: payload.to_owned(),
    }
}

impl Database {
    pub(crate) async fn new() -> Self {
        let dir = tempfile::tempdir().expect("folder");
        let observer = Arc::new(RecordingObserver::default());
        let path = dir.path().join("mivia.db");
        let store = SqliteStore::open(&path, StoreConfig::for_tests(), Arc::clone(&observer) as _)
            .await
            .expect("opened");
        Self {
            store,
            observer,
            _dir: dir,
        }
    }

    pub(crate) async fn write<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut dyn TelemetryRepo) -> Result<T, TxError> + Send + 'static,
    ) -> T {
        let written = self.store.write(move |tx| work(tx.telemetry())).await;
        written.expect("written")
    }

    pub(crate) async fn add(&self, rows: Vec<NewTelemetryRow>) {
        self.write(move |telemetry| telemetry.append(&rows, u64::MAX))
            .await;
    }

    pub(crate) async fn save_session(&self, session: &'static str, resource: &'static str) {
        self.write(move |telemetry| telemetry.save_session(session, resource))
            .await;
    }

    pub(crate) async fn unsent(&self) -> u64 {
        self.write(|telemetry| telemetry.unsent()).await.events
    }

    pub(crate) async fn sent(&self) -> Vec<TelemetryRow> {
        self.write(|telemetry| telemetry.sent_since(0)).await
    }

    pub(crate) fn writes(&self) -> usize {
        self.observer.commits().len()
    }
}
