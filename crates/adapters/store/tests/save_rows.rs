use mivia_domain::ids::{Fingerprint, ReportPartId, Timestamp};
use mivia_domain::naming::Language;
use mivia_domain::output::{Format, ProbeResult, ReportFolder, ReportHome};
use mivia_domain::path::WinPath;
use mivia_domain::report::PartNumber;
use mivia_ports::fs::Staged;
use mivia_ports::store::reports::SaveRow;
use mivia_ports::store::{StoreError, StoreExt, TxError};
use mivia_store::StoreConfig;
use rusqlite::Connection;

use crate::common::{Fixture, account, fixture, seed};
use crate::history::SCOPE;
use crate::reports::{DONE, NOW, add, closed, finish, folder_batch, spec};

fn path(text: &str) -> WinPath {
    WinPath::parse(text).unwrap()
}

async fn downloaded_part(fx: &Fixture) -> ReportPartId {
    seed(&fx.store, |tx| {
        let scope = account(tx, "a");
        let batch = folder_batch(tx, scope);
        let id = add(tx, scope, batch, "sub\\a.tif");
        finish(tx, scope, id, DONE);
        closed(tx, scope, batch);
        let repo = tx.reports(scope);
        let report = repo.waiting().unwrap()[0].id;
        repo.build(report, &spec(vec![Format::Pdf]), NOW).unwrap();
        let part = repo.parts(report).unwrap()[0];
        repo.requested(part, "srv", NOW).unwrap();
        let staged = Staged {
            size: 42,
            sha256: Fingerprint([7; 32]),
            head: b"%PDF-".to_vec(),
        };
        repo.downloaded(part, &path(r"C:\App\staging\1.pdf"), &staged)
            .unwrap();
        repo.intend(part, &path(r"D:\Lab\MiViA Berichte\intended.pdf"))
            .unwrap();
        part
    })
    .await
}

async fn read_after(changes: &str) -> Result<SaveRow, StoreError> {
    let fx = fixture(StoreConfig::for_tests()).await;
    let part = downloaded_part(&fx).await;
    let conn = Connection::open(fx.db()).unwrap();
    conn.execute_batch(changes).unwrap();
    drop(conn);
    let row = fx
        .store
        .write(move |tx| tx.reports(SCOPE).save_row(part))
        .await;
    fx.store.close().await.unwrap();
    row
}

async fn save_row_after(changes: &str) -> SaveRow {
    read_after(changes).await.unwrap()
}

#[tokio::test]
async fn every_column_of_a_save_row_reaches_its_own_field() {
    let row = save_row_after(
        "UPDATE report_part SET part_no = 2, part_count = 3; \
         UPDATE watched_folder SET probe_result = 'create-only';",
    )
    .await;
    let expected = SaveRow {
        id: row.id,
        format: Format::Pdf,
        part: PartNumber {
            number: 2,
            count: 3,
        },
        language: Language::De,
        label: "Run".to_owned(),
        closed_at: Timestamp(5_000),
        analysis_json: r#"{"en":"grain","de":"grain"}"#.to_owned(),
        variant_json: None,
        home: Some(ReportHome {
            root: path(r"D:\Lab"),
            folder: ReportFolder::Subfolder("MiViA Berichte".to_owned()),
        }),
        probe: Some(ProbeResult::CreateOnly),
        first_member: Some(path(r"D:\Lab\sub\a.tif")),
        staging: path(r"C:\App\staging\1.pdf"),
        size: 42,
        sha256: Fingerprint([7; 32]),
        intended: Some(path(r"D:\Lab\MiViA Berichte\intended.pdf")),
        update: None,
    };
    assert_eq!(row, expected);
}

#[tokio::test]
async fn a_report_with_its_own_folder_and_name_is_saved_there() {
    let row = save_row_after(
        r"UPDATE report SET custom_name = 'Named', folder = 'E:\Own', update_no = 4;",
    )
    .await;
    assert_eq!(row.label, "Named");
    assert_eq!(row.update, Some(4));
    assert_eq!(
        row.home,
        Some(ReportHome {
            root: path(r"E:\Own"),
            folder: ReportFolder::Custom(path(r"E:\Own"))
        })
    );
}

#[tokio::test]
async fn a_one_off_report_goes_to_the_folder_from_its_settings() {
    let row = save_row_after(
        r#"UPDATE batch SET folder_id = NULL,
           report_settings = '{"oneOffFolder":"E:\\Out\\Run 1"}';"#,
    )
    .await;
    assert_eq!(
        row.home,
        Some(ReportHome {
            root: path(r"E:\Out"),
            folder: ReportFolder::Subfolder("Run 1".to_owned())
        })
    );
    assert_eq!(row.probe, None);
}

#[tokio::test]
async fn a_report_without_any_folder_has_no_place_to_go() {
    let row = save_row_after("UPDATE batch SET folder_id = NULL;").await;
    assert_eq!(row.home, None);
}

#[tokio::test]
async fn the_variant_is_named_only_when_the_folder_asks_for_it() {
    let custom = "UPDATE batch_model_choice SET customization_id = 'fine', \
                  model_choice_key = 'grain:fine'; \
                  UPDATE report SET model_choice_key = 'grain:fine';";
    let hidden = save_row_after(custom).await;
    assert_eq!(hidden.variant_json, None);
    let shown = save_row_after(&format!(
        "{custom} UPDATE watched_folder SET variant_in_file_name = 1;"
    ))
    .await;
    assert_eq!(
        shown.variant_json.as_deref(),
        Some(r#"{"en":"fine","de":"fine"}"#)
    );
    assert_eq!(shown.analysis_json, r#"{"en":"grain","de":"grain"}"#);
}

#[tokio::test]
async fn a_probe_result_from_a_newer_version_does_not_stop_saving() {
    let row = save_row_after("UPDATE watched_folder SET probe_result = 'from-the-future';").await;
    assert_eq!(row.probe, None);
}

#[tokio::test]
async fn a_missing_value_is_reported_with_its_column() {
    let read = read_after("UPDATE report_part SET size = NULL;").await;
    assert!(
        matches!(&read, Err(StoreError::Tx(TxError::Corrupt(problem))) if problem == "column size"),
        "{read:?}"
    );
}

#[tokio::test]
async fn an_unreadable_value_is_reported_with_its_column() {
    let read = read_after("UPDATE report_part SET format = 'exe';").await;
    let expected = TxError::Corrupt("column format".to_owned());
    assert_eq!(read, Err(StoreError::Tx(expected)));
}
