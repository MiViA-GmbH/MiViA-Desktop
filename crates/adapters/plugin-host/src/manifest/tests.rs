use serde_json::{Value, json};

use super::{Manifest, ManifestError};
use mivia_plugin_sdk::v1::EventKind;

fn with(field: &str, value: Value) -> Result<Manifest, ManifestError> {
    let mut manifest = json!({
        "id": "demo",
        "name": "Demo",
        "version": "1.0.0",
        "protocol": 1,
        "exe": "demo.exe",
        "capabilities": ["series.read", "ui.window", "ui.command"],
        "files": { "demo.exe": "", "ui/index.html": "" }
    });
    manifest[field] = value;
    Manifest::read(manifest.to_string().as_bytes())
}

#[test]
fn a_plain_manifest_is_accepted() {
    let manifest = with("background", json!(["series.finished"])).unwrap();
    assert!(manifest.wakes_for(EventKind::SeriesFinished));
    assert!(!manifest.wakes_for(EventKind::SeriesChanged));
    assert!(with("window", json!("ui/index.html")).is_ok());
}

#[test]
fn a_manifest_for_a_newer_app_says_so() {
    let newer = |text: &str| Err(ManifestError::NewerApp(text.to_owned()));
    assert_eq!(with("protocol", json!(2)), newer("protocol 2"));
    assert_eq!(
        with("background", json!(["folder.added"])),
        newer("folder.added")
    );
    assert_eq!(
        with("background", json!(["models.changed"])),
        newer("models.changed")
    );
    let command = json!([{ "id": "x", "target": "result", "title": { "en": "X" } }]);
    assert_eq!(with("commands", command), newer("x"));
    let later = br#"{ "protocol": 2, "changed": true }"#;
    assert_eq!(Manifest::read(later), newer("protocol 2"));
    assert_eq!(
        with("capabilities", json!(["step.compute"])),
        newer("step.compute")
    );
}

#[test]
fn wrong_fields_are_named() {
    let cases = [
        ("id", json!("../evil")),
        ("id", json!("Demo")),
        ("name", json!(" ")),
        ("version", json!("one")),
        ("protocol", json!(0)),
        ("exe", json!("ui/index.html")),
        ("exe", json!("other.exe")),
        ("window", json!("ui/other.html")),
        (
            "commands",
            json!([{ "id": "x", "target": "series", "title": {} }]),
        ),
    ];
    for (field, value) in cases {
        assert_eq!(with(field, value), Err(ManifestError::Invalid(field)));
    }
}

#[test]
fn paths_stay_inside_the_plugin() {
    for path in [
        "../a.dll",
        "/a.dll",
        "c:/a.dll",
        "a\\b.dll",
        "a//b.dll",
        "ui/..",
        ".hidden",
        "nul.txt",
        "com1",
        "a.dll.",
        "A.dll",
        "a.dll:stream",
        "",
    ] {
        let files = json!({ "demo.exe": "", path: "" });
        assert_eq!(
            with("files", files),
            Err(ManifestError::Invalid("files")),
            "{path}"
        );
    }
}
