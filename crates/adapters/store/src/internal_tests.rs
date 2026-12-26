use std::fmt::Write as _;
use std::path::Path;

use rusqlite::Connection;

use crate::open::migrate_in_memory;

fn plan(conn: &Connection, query: &str) -> Vec<String> {
    let mut statement = conn
        .prepare(&format!("EXPLAIN QUERY PLAN {query}"))
        .unwrap();
    let nulls = std::iter::repeat_n(rusqlite::types::Null, statement.parameter_count());
    statement
        .query_map(rusqlite::params_from_iter(nulls), |row| {
            row.get::<_, String>(3)
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

const FORBIDDEN: &[&str] = &["USE TEMP B-TREE", "MULTI-INDEX OR", "AUTOMATIC"];

const RARE_OR_SMALL: &[&str] = &[
    "delete/images",
    "delete/jobs",
    "delete/member_reports",
    "delete/release_ledger",
    "delete/saved_parts",
    "export/custom_reports",
    "export/images",
    "export/series_reports",
    "folders/rebase_images",
    "intake/folder_choices",
    "pipeline/clamp_computations",
    "pipeline/leftover",
    "pipeline/leftovers",
    "pipeline/recover_submits",
    "reports/part_ids",
    "reports/recover_polls",
    "reports/recover_saves",
    "telemetry/candidates",
    "telemetry/oldest_unsent",
    "telemetry/pending_batch",
    "telemetry/release_batch",
    "telemetry/sent_since",
    "telemetry/unsent",
];

fn forbidden(line: &str) -> bool {
    let scans_table = line.starts_with("SCAN ") && !line.starts_with("SCAN json_each ");
    scans_table || FORBIDDEN.iter().any(|pattern| line.contains(pattern))
}

fn queries() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/sql");
    let topics = std::fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path());
    let mut queries = Vec::new();
    for topic in topics.filter(|path| path.is_dir()) {
        for file in std::fs::read_dir(&topic).unwrap() {
            let file = file.unwrap().path();
            let name = [topic.file_name(), file.file_stem()]
                .map(|part| part.unwrap().to_string_lossy().into_owned())
                .join("/");
            queries.push((name, std::fs::read_to_string(file).unwrap()));
        }
    }
    queries.sort();
    queries
}

#[test]
fn only_rare_or_small_queries_read_a_whole_table() {
    let conn = migrate_in_memory().unwrap();
    conn.pragma_update(None, "foreign_keys", false).unwrap();
    let mut report = String::new();
    let mut full_reads = Vec::new();
    for (name, query) in queries() {
        let lines = plan(&conn, &query);
        if lines.iter().any(|line| forbidden(line)) {
            full_reads.push(name.clone());
        }
        writeln!(report, "{name}:").unwrap();
        for line in lines {
            writeln!(report, "  {line}").unwrap();
        }
    }
    assert_eq!(full_reads, RARE_OR_SMALL);
    insta::assert_snapshot!("query_plans", report);
}

#[test]
fn accounts_from_before_issued_keys_have_no_issued_key_after_the_migration() {
    let mut conn = Connection::open_in_memory().unwrap();
    let migrations = crate::open::migrations();
    migrations.to_version(&mut conn, 4).unwrap();
    conn.execute(
        "INSERT INTO account (id, server_url, server_account_id, display_name) VALUES (1, 'u', 'a', 'A')",
        [],
    )
    .unwrap();
    migrations.to_latest(&mut conn).unwrap();
    let stored: Option<String> = conn
        .query_row(
            "SELECT issued_key_id FROM account WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored, None);
}

#[test]
fn migrations_are_valid() {
    crate::open::migrations().validate().unwrap();
}

#[test]
fn pre_migration_backups_keep_the_two_newest() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("mivia.db");
    let conn = Connection::open(&db).unwrap();
    conn.execute_batch("CREATE TABLE t (x INTEGER)").unwrap();
    for from in 1..=3 {
        crate::backup::before_migration(&conn, &db, from).unwrap();
    }
    let mut names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".bak-"))
        .collect();
    names.sort();
    assert_eq!(names, ["mivia.db.bak-2", "mivia.db.bak-3"]);
}
