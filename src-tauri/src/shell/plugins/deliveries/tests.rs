use std::collections::BTreeMap;

use super::super::Plugins;
use super::{
    AccountScope, Accounts, Delivered, Deliveries, Finished, known, replace_file, state_file,
};
use mivia_domain::ids::AccountId;

#[test]
fn a_plugin_gets_one_delivery_at_a_time_and_no_wake_is_lost() {
    let mut deliveries = Deliveries::default();
    assert!(deliveries.begin("a"));
    assert!(deliveries.begin("b"));
    assert!(!deliveries.begin("a"));
    assert!(deliveries.end("a"));
    assert!(!deliveries.end("b"));
    assert!(deliveries.begin("a"));
    assert!(!deliveries.end("a"));
}

fn series(id: &str, closed_at: &str, ready: bool) -> Finished {
    Finished {
        id: id.to_owned(),
        closed_at: closed_at.to_owned(),
        ready,
    }
}

#[test]
fn a_series_of_one_account_waits_while_another_one_goes_on() {
    let old = r#"{"since":"2026-01-01","confirmed":{}}"#;
    let mut accounts: Accounts = serde_json::from_str(old).unwrap();
    let [first, second] = [1, 2].map(|id| AccountScope(AccountId(id)));
    let waiting = series("1", "2026-01-02", true);
    accounts.of(first).compact(std::slice::from_ref(&waiting));
    let later = series("2", "2026-01-05", true);
    let other = accounts.of(second);
    assert!(other.is_due(&later));
    other
        .confirmed
        .insert(later.id.clone(), later.closed_at.clone());
    other.compact(&[later]);
    assert_eq!(other.since, "2026-01-05");
    let stored = serde_json::to_string(&accounts).unwrap();
    let mut accounts: Accounts = serde_json::from_str(&stored).unwrap();
    assert!(accounts.of(first).is_due(&waiting));
}

#[test]
fn an_unfinished_or_unconfirmed_series_keeps_its_place() {
    let mut delivered = Delivered {
        since: "2026-01-01".to_owned(),
        ..Delivered::default()
    };
    let seen = [
        series("1", "2026-01-02", true),
        series("2", "2026-01-03", false),
        series("3", "2026-01-04", true),
    ];
    for id in [0, 2] {
        let done: &Finished = &seen[id];
        delivered
            .confirmed
            .insert(done.id.clone(), done.closed_at.clone());
    }
    delivered.compact(&seen);
    assert_eq!(delivered.since, "2026-01-03");
    assert_eq!(delivered.confirmed.keys().collect::<Vec<_>>(), ["3"]);
    assert!(delivered.is_due(&seen[1]));
    assert!(!delivered.is_due(&seen[0]));
    assert!(!delivered.is_due(&seen[2]));
}

#[test]
fn when_all_is_delivered_only_the_latest_moment_is_kept() {
    let mut delivered = Delivered {
        since: "2026-01-01".to_owned(),
        ..Delivered::default()
    };
    let seen = [
        series("1", "2026-01-02", true),
        series("2", "2026-01-03", true),
    ];
    for done in &seen {
        delivered
            .confirmed
            .insert(done.id.clone(), done.closed_at.clone());
    }
    delivered.compact(&seen);
    assert_eq!(delivered.since, "2026-01-03");
    assert_eq!(delivered.confirmed.len(), 1);
    assert!(!delivered.is_due(&seen[1]));
    assert!(delivered.is_due(&series("9", "2026-01-03", true)));
    delivered.compact(&[]);
    assert_eq!(delivered.since, "2026-01-03");
}

#[test]
fn an_unreadable_state_is_an_error_and_not_a_fresh_start() {
    let dir = tempfile::tempdir().unwrap();
    let plugins = Plugins::new(dir.path());
    assert_eq!(known(&plugins, "a").unwrap(), None);
    let accounts = Accounts {
        since: "2026-01-01".to_owned(),
        accounts: BTreeMap::new(),
    };
    let file = state_file(&plugins, "a");
    replace_file(&file, &serde_json::to_vec(&accounts).unwrap()).unwrap();
    assert_eq!(known(&plugins, "a").unwrap(), Some(accounts));
    for cut_off in ["", r#"{"since":"20"#] {
        std::fs::write(&file, cut_off).unwrap();
        assert!(known(&plugins, "a").is_err());
    }
}
