use serde_json::json;

use super::filter;

const TODAY: jiff::civil::Date = jiff::civil::date(2026, 10, 12);

#[test]
fn an_empty_quarantine_runs_every_test() {
    assert_eq!(filter(&json!({ "entry": [] }), TODAY), "all()");
}

#[test]
fn live_entries_are_excluded_and_expired_ones_run_again() {
    let value = json!({ "entry": [
        { "test": "mivia-store::writer::flaky", "expires": "2026-10-20" },
        { "test": "mivia-os::watch::slow", "expires": "2026-10-01" },
    ] });
    assert_eq!(
        filter(&value, TODAY),
        "not ((package(mivia-store) & test(=writer::flaky)))"
    );
}
