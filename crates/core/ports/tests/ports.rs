use std::fmt::Debug;

use mivia_domain::ids::Timestamp;
use mivia_ports::ipc::change::{Change, StoreChanged};
use mivia_ports::ipc::error::{AppError, AppErrorKind};
use mivia_ports::ipc::history::{HistoryCursor, HistoryFilter, HistoryPage, HistoryRow};
use mivia_ports::ipc::screens::{AnalysisView, AttentionSeries, NeedsAttention};
use mivia_ports::ipc::views::{
    BatchCounts, BatchItem, BatchItemsPage, BatchSummary, BatchView, ComputationItem, FolderView,
    FoldersView, NeedsAttentionView, OriginView,
};
use mivia_ports::store::history::Trigger;
use mivia_ports::time::{
    iso_utc, iso_with_offset, offset_minutes, parse_iso_utc, utc_date, utc_stamp,
};
use serde::Serialize;
use serde::de::DeserializeOwned;

fn round_trip<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: &T) -> String {
    let json = serde_json::to_string(value).unwrap();
    let back: T = serde_json::from_str(&json).unwrap();
    assert_eq!(&back, value);
    json
}

fn summary(origin: OriginView) -> BatchSummary {
    BatchSummary {
        id: "7".to_owned(),
        label: "Probe 12".to_owned(),
        origin,
        open: false,
        opened_at: iso_utc(Timestamp(0)),
        closed_at: Some(iso_utc(Timestamp(1_000))),
        counts: BatchCounts {
            files: 3,
            done: 2,
            failed: 1,
            problems: 1,
            active: 0,
            reports_saved: 1,
            reports_problem: 0,
            reports_total: 1,
            reports_stale: 0,
        },
        needs_attention: true,
        closure_reason: Some("quiet_period".to_owned()),
    }
}

#[test]
fn views_round_trip_with_camel_case_fields() {
    let folder = summary(OriginView::Folder {
        folder_id: "2".to_owned(),
    });
    let json = round_trip(&folder);
    assert!(json.contains(r#""origin":{"kind":"folder","folderId":"2"}"#));
    assert!(json.contains(r#""reportsSaved":1"#));
    let row = |summary: BatchSummary| HistoryRow {
        summary,
        analyses: Vec::new(),
        matched: None,
        saved_part: Some("3".to_owned()),
    };
    round_trip(&HistoryPage {
        revision: "4".to_owned(),
        head: vec![row(summary(OriginView::OneOff))],
        rows: vec![row(folder.clone())],
        next: Some(HistoryCursor {
            key: "9".to_owned(),
            id: "7".to_owned(),
        }),
    });
    round_trip(&HistoryFilter::default());
    let attention = round_trip(&NeedsAttentionView {
        revision: "4".to_owned(),
        items: vec![NeedsAttention::ReportNotSaved {
            series: AttentionSeries {
                id: "7".to_owned(),
                label: "Probe 12".to_owned(),
            },
            part_id: "3".to_owned(),
        }],
        total: 1,
    });
    assert!(attention.contains(r#""kind":"reportNotSaved","series":{"id":"7""#));
    round_trip(&BatchView {
        revision: "4".to_owned(),
        summary: folder.clone(),
        analyses: vec![AnalysisView {
            key: "grain:".to_owned(),
            model_id: "grain".to_owned(),
            names: [("en".to_owned(), "Grain size".to_owned())].into(),
        }],
        renamable: true,
    });
    round_trip(&BatchItemsPage {
        revision: "4".to_owned(),
        items: vec![BatchItem {
            id: "1".to_owned(),
            label: "a.tif".to_owned(),
            state: "uploaded".to_owned(),
            reason: None,
            computations: vec![ComputationItem {
                id: "1".to_owned(),
                model_choice_key: "m:".to_owned(),
                state: "done".to_owned(),
                reason: Some("reused".to_owned()),
            }],
        }],
        next: None,
    });
    round_trip(&FoldersView {
        revision: "4".to_owned(),
        folders: vec![FolderView {
            id: "2".to_owned(),
            name: "Lab".to_owned(),
            path: r"D:\Lab".to_owned(),
            position: 0,
            paused: false,
            missing: false,
            waiting_since: Some("2026-10-12T08:30:00.000Z".to_owned()),
            quiet_seconds: 60,
            report_folder: None,
            open_series: None,
            last_series: Some(folder.clone()),
            latest_report: Some("3".to_owned()),
        }],
    });
    let changed = StoreChanged {
        from_revision: "3".to_owned(),
        to_revision: "4".to_owned(),
        changes: vec![
            Change::BatchSummary {
                batch_id: "7".to_owned(),
                summary: folder,
            },
            Change::BatchItems {
                batch_id: "7".to_owned(),
            },
            Change::Folder { id: "2".to_owned() },
            Change::Reports {
                batch_id: "7".to_owned(),
            },
            Change::NeedsAttention,
            Change::Holds,
            Change::Catalogue,
            Change::Settings,
            Change::History,
            Change::All,
        ],
    };
    assert!(round_trip(&changed).contains(r#"{"type":"batchItems","batchId":"7"}"#));
}

#[test]
fn app_error_carries_signature_and_reportable_flag() {
    let error = AppError::new(
        AppErrorKind::Contract,
        Some("bad_json"),
        "unexpected body".to_owned(),
        "submit",
    );
    assert_eq!(&*error.signature, "contract:bad_json:submit");
    assert!(error.reportable);
    let hold = AppError::new(AppErrorKind::Hold, None, "offline".to_owned(), "upload");
    assert_eq!(&*hold.signature, "hold:-:upload");
    assert!(!hold.reportable);
    assert!(round_trip(&error).contains(r#""kind":"contract""#));
}

#[test]
fn timestamps_format_as_iso_utc() {
    assert_eq!(iso_utc(Timestamp(0)), "1970-01-01T00:00:00.000Z");
    assert_eq!(
        iso_utc(Timestamp(1_791_594_123_456)),
        "2026-10-10T01:02:03.456Z"
    );
    assert_eq!(
        iso_utc(Timestamp(951_782_400_000)),
        "2000-02-29T00:00:00.000Z"
    );
    assert_eq!(iso_utc(Timestamp(-1)), "1969-12-31T23:59:59.999Z");
    assert_eq!(utc_date(Timestamp(4_107_542_399_999)), "2100-02-28");
}

#[test]
fn iso_times_parse_back_and_carry_local_offsets() {
    for at in [0, 1_000, 1_760_000_123_456, -86_400_001] {
        assert_eq!(parse_iso_utc(&iso_utc(Timestamp(at))), Some(Timestamp(at)));
    }
    assert_eq!(
        parse_iso_utc("2026-10-10T08:00:00Z"),
        Some(Timestamp(1_791_619_200_000))
    );
    assert_eq!(parse_iso_utc("2026-13-10T08:00:00Z"), None);
    assert_eq!(parse_iso_utc("2026-10-10 08:00:00"), None);
    let at = Timestamp(1_791_619_200_000);
    let local = utc_stamp(at.plus_ms(120 * 60_000));
    assert_eq!(offset_minutes(local, utc_stamp(at)), 120);
    assert_eq!(iso_with_offset(at, 120), "2026-10-10T10:00:00+02:00");
    assert_eq!(iso_with_offset(at, -330), "2026-10-10T02:30:00-05:30");
}

#[test]
fn times_no_calendar_can_hold_stay_at_its_edge() {
    assert_eq!(iso_utc(Timestamp(i64::MAX)).get(..10), Some("9999-12-30"));
    assert_eq!(parse_iso_utc("2026-02-31T08:00:00Z"), None);
}

#[test]
fn the_codes_of_who_started_a_change_never_change() {
    let codes = [
        (Trigger::User, "user"),
        (Trigger::Folder, "folder"),
        (Trigger::SendTo, "send_to"),
        (Trigger::Automatic, "automatic"),
    ];
    for (trigger, code) in codes {
        assert_eq!(trigger.to_string(), code);
    }
}
