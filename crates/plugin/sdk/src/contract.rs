use std::collections::BTreeSet;

use crate::capability::Capability;
use crate::start::SDK_VERSION;

const FILES: [&str; 4] = [
    include_str!("../proto/mivia/plugin/v1/plugin.proto"),
    include_str!("../proto/mivia/plugin/v1/data.proto"),
    include_str!("../proto/mivia/plugin/v1/result.proto"),
    include_str!("../proto/mivia/plugin/v1/provide.proto"),
];
const PROMISED: &str = include_str!("../proto/mivia/plugin/v1/promised.txt");
const REFERENCE: &str = include_str!("../../../../docs/plugins/reference.md");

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

fn name_of(entry: &str) -> &str {
    let name = entry.split(" = ").next().unwrap_or_default();
    name.rsplit(' ').next().unwrap_or_default()
}

#[test]
fn the_reference_describes_every_call_with_its_fields() {
    let all: Vec<String> = FILES.iter().flat_map(|file| entries(file)).collect();
    let calls = all.iter().filter_map(|entry| entry.split_once(" rpc "));
    let mut gaps = Vec::new();
    for (_, call) in calls {
        let name = call.split('(').next().unwrap_or_default();
        let start = format!("| `{name}` |");
        let Some(row) = REFERENCE.lines().find(|line| line.starts_with(&start)) else {
            gaps.push(name.to_owned());
            continue;
        };
        let owners = [format!("{name}Request "), format!("{name}Response ")];
        let fields = all.iter().filter(|entry| {
            let is_field = |message: &String| entry.starts_with(message);
            owners.iter().any(is_field)
        });
        for field in fields.map(|entry| name_of(entry)) {
            if !row.contains(&format!("`{field}`")) {
                gaps.push(format!("{name}: {field}"));
            }
        }
    }
    assert!(gaps.is_empty(), "not in reference.md: {gaps:#?}");
}

#[test]
fn the_reference_names_every_capability_value_and_result_part() {
    let all: Vec<String> = FILES.iter().flat_map(|file| entries(file)).collect();
    let mut names: Vec<String> = Capability::ALL
        .iter()
        .map(|capability| capability.as_str().to_owned())
        .collect();
    for (owner, prefix) in [
        ("EventKind ", "EVENT_KIND_"),
        ("ProblemKind ", "PROBLEM_KIND_"),
        ("WaitReason ", "WAIT_REASON_"),
        ("JobState ", "JOB_STATE_"),
        ("ExportOutcome ", "EXPORT_OUTCOME_"),
        ("OwnPlace ", "OWN_PLACE_"),
        ("Verdict ", "VERDICT_"),
        ("Part.part ", ""),
    ] {
        let values = all.iter().filter(|entry| entry.starts_with(owner));
        let found = values.map(|entry| name_of(entry).trim_start_matches(prefix).to_owned());
        names.extend(found.filter(|name| name != "UNSPECIFIED"));
    }
    names.retain(|name| !REFERENCE.contains(&format!("`{name}`")));
    assert!(names.is_empty(), "not in reference.md: {names:#?}");
}
