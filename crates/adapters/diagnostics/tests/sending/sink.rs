use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use async_trait::async_trait;
use mivia_diagnostics::{QUEUE_CAPACITY, SqliteTelemetrySink, WRITE_AT};
use mivia_domain::ids::{FolderId, Timestamp};
use mivia_ports::store::telemetry::{Dropped, MAX_UNSENT_BYTES, NewTelemetryRow, SENT_KEPT_MS};
use mivia_ports::store::{Erased, Store, StoreError, TxWork};
use mivia_ports::telemetry::{FolderPaused, ProductEvent, TelemetrySink, UiView, View};
use mivia_testkit::clock::ManualClock;

use crate::NOW;
use crate::database::{Database, row};

struct BrokenStore;

#[async_trait]
impl Store for BrokenStore {
    async fn write_erased(&self, _work: TxWork) -> Result<Erased, StoreError> {
        Err(StoreError::Unavailable)
    }
}

struct Rig {
    clock: Arc<ManualClock>,
    wakes: Arc<AtomicU32>,
    database: Database,
    sink: SqliteTelemetrySink,
}

async fn rig(enabled: bool) -> Rig {
    let clock = Arc::new(ManualClock::new(Timestamp(NOW)));
    let wakes = Arc::new(AtomicU32::new(0));
    let counter = Arc::clone(&wakes);
    let sink = SqliteTelemetrySink::new(
        Arc::clone(&clock) as _,
        ("mdt-test".to_owned(), "install-a".to_owned()),
        enabled,
        Box::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        }),
    );
    Rig {
        clock,
        wakes,
        database: Database::new().await,
        sink,
    }
}

fn view() -> ProductEvent {
    UiView {
        state: Some(View::SingleImages),
    }
    .into()
}

fn paused() -> ProductEvent {
    FolderPaused {
        folder_id: Some(FolderId(7)),
    }
    .into()
}

impl Rig {
    fn record(&self, events: usize) {
        for _ in 0..events {
            self.sink.record(view());
        }
    }

    fn wakes(&self) -> u32 {
        self.wakes.load(Ordering::SeqCst)
    }

    async fn writes_to_persist(&self) -> usize {
        let before = self.database.writes();
        let persisted = self.sink.persist(&self.database.store).await;
        persisted.expect("persisted");
        self.database.writes() - before
    }
}

#[tokio::test]
async fn events_wait_in_memory_and_wake_the_writer_when_first_or_many() {
    let rig = rig(true).await;
    rig.sink.set_account(Some("acct-1".to_owned()));
    rig.record(1);
    assert_eq!((rig.sink.stats().buffered, rig.wakes()), (1, 1));
    rig.record(WRITE_AT - 2);
    assert_eq!(rig.wakes(), 1);
    rig.record(1);
    assert_eq!(rig.wakes(), 2);
    rig.sink
        .persist(&rig.database.store)
        .await
        .expect("persisted");
    assert_eq!(rig.sink.stats().buffered, 0);
    assert_eq!(rig.database.unsent().await, WRITE_AT as u64);
    let first = rig
        .database
        .write(|telemetry| telemetry.candidates(1))
        .await;
    let row = &first[0];
    assert_eq!(row.account_id.as_deref(), Some("acct-1"));
    assert_eq!(
        (row.session_id.as_str(), row.recorded_at),
        ("mdt-test", NOW)
    );
    assert_eq!((row.name.as_str(), row.interaction), ("ui.view", true));
}

#[tokio::test]
async fn a_disabled_sink_keeps_nothing_and_clears_what_was_waiting() {
    let rig = rig(false).await;
    assert!(!rig.sink.enabled());
    rig.record(1);
    assert_eq!(rig.sink.stats().buffered, 0);
    let rig = self::rig(true).await;
    rig.database.add(vec![row("mdt-test", NOW, "{}")]).await;
    rig.record(1);
    rig.sink
        .set_enabled(&rig.database.store, true)
        .await
        .expect("set");
    assert_eq!(rig.database.unsent().await, 1);
    rig.sink
        .set_enabled(&rig.database.store, false)
        .await
        .expect("set");
    assert!(!rig.sink.enabled());
    assert_eq!(rig.sink.stats().buffered, 0);
    assert_eq!(rig.database.unsent().await, 0);
}

#[tokio::test]
async fn a_full_queue_counts_drops_by_priority() {
    let rig = rig(true).await;
    rig.record(QUEUE_CAPACITY);
    rig.record(1);
    rig.sink.record(paused());
    let stats = rig.sink.stats();
    assert_eq!(stats.buffered, QUEUE_CAPACITY as u64);
    assert_eq!(
        stats.dropped,
        Dropped {
            core: 1,
            interaction: 1
        }
    );
}

#[tokio::test]
async fn failed_writes_count_as_dropped() {
    let rig = rig(true).await;
    rig.record(3);
    assert!(rig.sink.persist(&BrokenStore).await.is_err());
    assert_eq!(rig.sink.stats().dropped.core, 3);
}

#[tokio::test]
async fn caps_are_enforced_every_minute_or_thousand_events() {
    const ROWS_ONLY: usize = 1;
    const ROWS_AND_CAPS: usize = 2;
    let rig = rig(true).await;
    rig.record(1);
    assert_eq!(rig.writes_to_persist().await, ROWS_AND_CAPS);
    rig.clock.advance(59_999);
    rig.record(1);
    assert_eq!(rig.writes_to_persist().await, ROWS_ONLY);
    rig.clock.advance(1);
    rig.record(1);
    assert_eq!(rig.writes_to_persist().await, ROWS_AND_CAPS);
    rig.record(999);
    assert_eq!(rig.writes_to_persist().await, ROWS_ONLY);
    rig.record(1);
    assert_eq!(rig.writes_to_persist().await, ROWS_AND_CAPS);
}

#[tokio::test]
async fn events_deleted_by_a_cap_count_as_dropped() {
    let rig = rig(true).await;
    let size = usize::try_from(MAX_UNSENT_BYTES).expect("size") + 1;
    let core = NewTelemetryRow {
        interaction: false,
        ..row("mdt-test", NOW, &"a".repeat(size))
    };
    rig.database.add(vec![core]).await;
    rig.record(1);
    rig.writes_to_persist().await;
    let one_each = Dropped {
        core: 1,
        interaction: 1,
    };
    assert_eq!(rig.sink.stats().dropped, one_each);
    assert_eq!(rig.database.unsent().await, 0);
}

#[tokio::test]
async fn maintenance_prunes_old_sent_rows_and_enforces_caps() {
    let rig = rig(true).await;
    let kept_since = NOW - SENT_KEPT_MS;
    for (batch, sent_at) in [("old", kept_since - 1), ("kept", kept_since)] {
        rig.database.add(vec![row("mdt-test", NOW, "{}")]).await;
        rig.database
            .write(move |telemetry| {
                let seqs: Vec<i64> = telemetry.candidates(1)?.iter().map(|row| row.seq).collect();
                telemetry.assign_batch(batch, &seqs)?;
                telemetry.mark_sent(batch, sent_at)
            })
            .await;
    }
    let size = usize::try_from(MAX_UNSENT_BYTES).expect("size") + 1;
    rig.database
        .add(vec![row("mdt-test", NOW, &"a".repeat(size))])
        .await;
    let maintained = rig.sink.maintain(&rig.database.store).await;
    maintained.expect("maintained");
    let sent = rig.database.sent().await;
    let batches: Vec<_> = sent.iter().map(|row| row.batch_id.as_deref()).collect();
    assert_eq!(batches, [Some("kept")]);
    assert_eq!(rig.database.unsent().await, 0);
}

#[tokio::test]
async fn a_session_keeps_its_resource() {
    let rig = rig(true).await;
    let resource = r#"{"os":"windows"}"#;
    let begun = rig
        .sink
        .begin_session(&rig.database.store, resource.to_owned())
        .await;
    begun.expect("saved");
    let stored = rig
        .database
        .write(|telemetry| telemetry.session_resource("mdt-test"))
        .await;
    assert_eq!(stored.as_deref(), Some(resource));
}
