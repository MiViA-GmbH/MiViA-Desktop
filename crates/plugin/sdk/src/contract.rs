use std::collections::BTreeSet;

use crate::start::SDK_VERSION;

const FILES: [&str; 4] = [
    include_str!("../proto/mivia/plugin/v1/plugin.proto"),
    include_str!("../proto/mivia/plugin/v1/data.proto"),
    include_str!("../proto/mivia/plugin/v1/result.proto"),
    include_str!("../proto/mivia/plugin/v1/provide.proto"),
];
const PROMISED: &str = include_str!("../proto/mivia/plugin/v1/promised.txt");

fn entries(file: &str) -> Vec<String> {
    let mut place: Vec<&str> = Vec::new();
    let mut found = Vec::new();
    for line in file.lines().map(str::trim) {
        let words: Vec<&str> = line.split_whitespace().collect();
        if line.ends_with('{') {
            place.push(words.get(1).copied().unwrap_or_default());
        } else if line == "}" {
            place.pop();
        } else if !place.is_empty() && line.ends_with(';') {
            found.push(format!("{} {line}", place.join(".")));
        }
    }
    found
}

#[test]
fn a_changed_contract_raises_the_version() {
    let present: BTreeSet<String> = FILES.iter().flat_map(|file| entries(file)).collect();
    let (version, promised) = PROMISED.split_once('\n').unwrap();
    let promised: BTreeSet<String> = promised.lines().map(str::to_owned).collect();
    let gone: Vec<&String> = promised.difference(&present).collect();
    let added: Vec<&String> = present.difference(&promised).collect();
    assert!(promised.len() > 300);
    assert!(gone.is_empty(), "changed or removed: {gone:#?}");
    assert!(
        added.is_empty(),
        "raise the version and list in promised.txt: {added:#?}"
    );
    assert_eq!(version, SDK_VERSION.to_string());
}
