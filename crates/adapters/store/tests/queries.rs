use mivia_domain::computation::{ComputationEvent, JobOutcome};
use mivia_domain::hold::{Access, Gate, HoldReason};
use mivia_domain::ids::{BatchId, Timestamp};
use mivia_domain::label::LabelRule;
use mivia_domain::output::ReportFolder;
use mivia_domain::path::WinPath;
use mivia_domain::source_file::SourceFileEvent;
use mivia_ports::ipc::history::HistoryFilter;
use mivia_ports::ipc::screens::NeedsAttention;
use mivia_ports::queries::Queries;
use mivia_ports::store::pipeline::JobRecord;
use mivia_ports::store::{NewComputation, NewFolder, NewReport, StoreExt};
use mivia_store::StoreConfig;

use crate::common::{
    account, closed_batch, fixture, new_batch, new_file, seed, uploaded_computation,
};

#[tokio::test]
async fn history_pages_by_closing_order_with_open_head() {
    let fx = fixture(StoreConfig::for_tests()).await;
    let scope = seed(&fx.store, |tx| {
        let scope = account(tx, "a");
        for n in 0..102 {
            closed_batch(tx, scope, &format!("S{n}"));
        }
        tx.batches(scope).open(&new_batch("open")).unwrap();
        scope
    })
    .await;
    let first = fx
        .store
        .list_history(scope, HistoryFilter::default(), None)
        .await
        .unwrap();
    assert_eq!(first.head.len(), 1);
    assert_eq!(first.rows.len(), 100);
    assert_eq!(first.rows[0].summary.label, "S101");
    let next = first.next.clone().unwrap();
    assert_eq!(next.id, first.rows[99].summary.id);
    let second = fx
        .store
        .list_history(scope, HistoryFilter::default(), Some(next))
        .await
        .unwrap();
    assert_eq!(second.head, []);
    let labels: Vec<_> = second
        .rows
        .iter()
        .map(|row| row.summary.label.as_str())
        .collect();
    assert_eq!(labels, ["S1", "S0"]);
    assert_eq!(second.next, None);
}

#[tokio::test]
async fn problems_raise_attention_and_items_list_in_arrival_order() {
    let fx = fixture(StoreConfig::for_tests()).await;
    let (scope, batch) = seed(&fx.store, |tx| {
        let scope = account(tx, "a");
        let batch = tx.batches(scope).open(&new_batch("S")).unwrap();
        let first = tx
            .source_files(scope)
            .add(&new_file(batch, "b.tif"))
            .unwrap();
        tx.source_files(scope)
            .add(&new_file(batch, "a.tif"))
            .unwrap();
        for event in [SourceFileEvent::ReadinessPassed, SourceFileEvent::TooLarge] {
            tx.source_files(scope)
                .apply(first, event, Timestamp(3))
                .unwrap();
        }
        (scope, batch)
    })
    .await;
    let attention = fx.store.list_needs_attention(scope).await.unwrap();
    assert_eq!(attention.total, 1);
    assert!(matches!(
        &attention.items[..],
        [NeedsAttention::SeriesProblems { problems: 1, first: Some(first), .. }] if first.name == "b.tif"
    ));
    let view = fx.store.get_batch(scope, batch).await.unwrap().unwrap();
    assert_eq!(view.summary.counts.files, 2);
    assert!(view.summary.needs_attention);
    let items = fx.store.list_batch_items(scope, batch, None).await.unwrap();
    let states: Vec<_> = items
        .items
        .iter()
        .map(|i| (i.label.as_str(), i.state.as_str()))
        .collect();
    assert_eq!(states, [("b.tif", "rejected"), ("a.tif", "detected")]);
    assert_eq!(fx.store.get_batch(scope, BatchId(99)).await.unwrap(), None);
}

#[tokio::test]
async fn folders_list_by_position_and_claims_follow_holds() {
    let fx = fixture(StoreConfig::for_tests()).await;
    let scope = seed(&fx.store, |tx| {
        let scope = account(tx, "a");
        for (position, name) in [(1, "B"), (0, "A")] {
            tx.folders(scope)
                .add(&NewFolder {
                    path: WinPath::parse(&format!(r"D:\{name}")).unwrap(),
                    position,
                    quiet_period_ms: 2_000,
                    label_rule: LabelRule::Auto,
                    report_settings_json: "{}".to_owned(),
                    report_folder: ReportFolder::BesideSeries,
                    model_choices: Vec::new(),
                })
                .unwrap();
        }
        let batch = tx.batches(scope).open(&new_batch("S")).unwrap();
        uploaded_computation(tx, scope, batch);
        scope
    })
    .await;
    let folders = fx.store.list_folders(scope).await.unwrap();
    let paths: Vec<_> = folders.folders.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, [r"D:\A", r"D:\B"]);
    assert_eq!(folders.folders[0].name, "A");
    assert_eq!(folders.folders[0].report_folder, None);
    let due = move |tx: &mut dyn mivia_ports::store::WriteTx| {
        tx.pipeline(scope).submit_due(Timestamp(5_000), &[], &[])
    };
    assert_eq!(fx.store.write(due).await.unwrap().len(), 1);
    let blocked = fx
        .store
        .write(move |tx| {
            tx.holds(scope)
                .raise(HoldReason::Offline, Timestamp(1), Some(Timestamp(2)))?;
            tx.holds(scope).access(Gate::Submit)
        })
        .await
        .unwrap();
    assert_eq!(blocked, Access::Blocked);
    assert_eq!(fx.store.write(due).await.unwrap(), []);
    let probes = fx
        .store
        .write(move |tx| tx.holds(scope).due_for_probe(Timestamp(5)))
        .await
        .unwrap();
    assert_eq!(probes, [HoldReason::Offline]);
}

#[tokio::test]
async fn claims_follow_state_and_skip_in_flight_ids() {
    let fx = fixture(StoreConfig::for_tests()).await;
    let claims = seed(&fx.store, |tx| {
        let scope = account(tx, "a");
        let batch = tx.batches(scope).open(&new_batch("S")).unwrap();
        let computation = uploaded_computation(tx, scope, batch);
        let now = Timestamp(2_000);
        let submit = tx.pipeline(scope).submit_due(now, &[], &[]).unwrap();
        let in_flight = tx
            .pipeline(scope)
            .submit_due(now, &[computation], &[])
            .unwrap();
        tx.computations(scope)
            .apply(computation, ComputationEvent::SubmitClaimed, now)
            .unwrap();
        let job = JobRecord {
            job_id: "job-1".to_owned(),
            outcome: JobOutcome::Pending,
            result_id: None,
            submitted_at: now,
            next_poll_at: now,
        };
        tx.pipeline(scope)
            .record_job(computation, &job, now)
            .unwrap();
        let poll = tx.pipeline(scope).poll_due(now, &[], 10).unwrap();
        let report = tx
            .reports(scope)
            .create(&NewReport {
                batch_id: batch,
                model_choice_key: "grain:".to_owned(),
                formats: vec!["pdf".to_owned()],
                language: "en".to_owned(),
                created_at: now,
                app_version: "2.0.0".to_owned(),
                members: vec![(computation, "a.tif".to_owned())],
            })
            .unwrap();
        let parts = tx.reports(scope).parts(report).unwrap();
        let request = tx
            .reports(scope)
            .next_request(now)
            .unwrap()
            .map(|r| r.unwrap().id);
        let idle_poll = tx.reports(scope).poll_due(now).unwrap().is_empty();
        tx.reports(scope).requested(parts[0], "srv-1", now).unwrap();
        let busy = tx.reports(scope).in_flight().unwrap();
        let report_poll = tx.reports(scope).poll_due(now).unwrap();
        (
            matches!(&submit[..], [row] if row.id == computation),
            in_flight.is_empty(),
            matches!(&poll[..], [row] if row.id == computation),
            request == Some(parts[0]),
            idle_poll && busy,
            matches!(&report_poll[..], [Ok(row)] if row.server_id == "srv-1"),
        )
    })
    .await;
    assert_eq!(claims, (true, true, true, true, true, true));
}

#[tokio::test]
async fn preview_reads_stay_inside_the_account() {
    let fx = fixture(StoreConfig::for_tests()).await;
    let found = seed(&fx.store, |tx| {
        let (mine, other) = (account(tx, "a"), account(tx, "b"));
        let batch = tx.batches(mine).open(&new_batch("S")).unwrap();
        let file = tx
            .source_files(mine)
            .add(&new_file(batch, "a.tif"))
            .unwrap();
        let computation = tx
            .computations(mine)
            .add(&NewComputation {
                batch_id: batch,
                source_file_id: file,
                model_choice_key: "grain:".to_owned(),
                model_version: None,
                app_version: "2.0.0".to_owned(),
                next_attempt_at: Timestamp(1_000),
                reused_from: None,
            })
            .unwrap();
        let mut read = |scope| {
            (
                tx.pipeline(scope).preview_source(file).unwrap(),
                tx.pipeline(scope).preview_job(computation).unwrap(),
                tx.pipeline(scope).preview_model(computation).unwrap(),
            )
        };
        (read(mine), read(other))
    })
    .await;
    assert_eq!(
        found,
        (
            (
                Some(WinPath::parse(r"D:\Lab\a.tif").unwrap()),
                None,
                Some("grain".to_owned())
            ),
            (None, None, None)
        )
    );
}

#[tokio::test]
async fn an_unknown_hold_of_a_newer_version_stops_new_work() {
    let fx = fixture(StoreConfig::for_tests()).await;
    let scope = seed(&fx.store, |tx| {
        let scope = account(tx, "a");
        let batch = tx.batches(scope).open(&new_batch("S")).unwrap();
        uploaded_computation(tx, scope, batch);
        scope
    })
    .await;
    let database = rusqlite::Connection::open(fx.db()).unwrap();
    database
        .execute_batch(
            "INSERT INTO account_hold (account_id, reason, since) VALUES (1, 'from-the-future', 0)",
        )
        .unwrap();
    let (due, access) = fx
        .store
        .write(move |tx| {
            let due = tx.pipeline(scope).submit_due(Timestamp(5_000), &[], &[])?;
            Ok((due, tx.holds(scope).access(Gate::Submit)?))
        })
        .await
        .unwrap();
    assert_eq!((due, access), (Vec::new(), Access::Blocked));
}
