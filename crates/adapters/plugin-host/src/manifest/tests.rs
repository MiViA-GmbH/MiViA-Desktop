use serde_json::{Value, json};

use super::{Manifest, ManifestError};
use mivia_plugin_sdk::v1::EventKind;
use mivia_plugin_sdk::{OLDEST_SDK_VERSION, SDK_VERSION};

fn with(field: &str, value: Value) -> Result<Manifest, ManifestError> {
    let mut manifest = json!({
        "id": "demo",
        "name": "Demo",
        "version": "1.0.0",
        "sdk": SDK_VERSION,
        "exe": "demo.exe",
        "capabilities": [
            "series.read", "ui.window", "ui.command",
            "settings.own", "source.provide", "format.provide", "export.provide"
        ],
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
    let next = format!("SDK {}", SDK_VERSION + 1);
    let newer = |text: &str| Err(ManifestError::NewerApp(text.to_owned()));
    assert_eq!(with("sdk", json!(SDK_VERSION + 1)), newer(&next));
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
    let later = json!({ "sdk": SDK_VERSION + 1, "changed": true }).to_string();
    assert_eq!(Manifest::read(later.as_bytes()), newer(&next));
    let old = OLDEST_SDK_VERSION - 1;
    assert_eq!(with("sdk", json!(old)), Err(ManifestError::OldPlugin(old)));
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

fn source(change: &Value) -> Value {
    let mut source = json!({ "point": "source.provide", "id": "camera", "title": { "en": "C" } });
    for (key, value) in change.as_object().unwrap() {
        source[key] = value.clone();
    }
    source
}

fn field(change: &Value) -> Value {
    let mut field = json!({ "name": "port", "kind": "number", "title": { "en": "P" } });
    for (key, value) in change.as_object().unwrap() {
        field[key] = value.clone();
    }
    field
}

#[test]
fn provided_points_and_fields_are_checked() {
    let raw = json!({ "point": "format.provide", "id": "raw", "extensions": ["czi"] });
    assert!(with("provides", json!([source(&json!({})), source(&raw)])).is_ok());
    let wrong = [
        json!({ "id": "../x" }),
        json!({ "title": {} }),
        json!({ "point": "series.read" }),
        json!({ "point": "compute.provide" }),
        json!({ "point": "format.provide" }),
        json!({ "extensions": ["czi"] }),
        json!({ "point": "format.provide", "extensions": [".CZI"] }),
        json!({ "icon": "missing.svg" }),
        json!({ "point": "export.provide", "options": [field(&json!({ "kind": "password" }))] }),
    ];
    for change in wrong {
        let found = with("provides", json!([source(&change)]));
        assert_eq!(found, Err(ManifestError::Invalid("provides")), "{change}");
    }
    let twice = json!([source(&json!({})), source(&json!({}))]);
    assert!(with("provides", twice).is_err());

    let choice = json!({ "kind": "choice", "choices": [{ "value": "a", "title": { "en": "A" } }] });
    let good = [json!({}), json!({ "default": 80 }), choice];
    for change in good {
        assert!(with("settings", json!([field(&change)])).is_ok());
    }
    let wrong = [
        json!({ "name": "" }),
        json!({ "default": "80" }),
        json!({ "kind": "choice" }),
        json!({ "kind": "password", "default": "x" }),
    ];
    for change in wrong {
        let found = with("settings", json!([field(&change)]));
        assert_eq!(found, Err(ManifestError::Invalid("settings")), "{change}");
    }
}

#[test]
fn unknown_points_and_fields_need_a_newer_app() {
    let later = with(
        "provides",
        json!([source(&json!({ "point": "image.stack" }))]),
    );
    assert_eq!(
        later,
        Err(ManifestError::NewerApp("image.stack".to_owned()))
    );
    for field_of in [
        with("later", json!(1)),
        with("provides", json!([source(&json!({ "later": 1 }))])),
        with("settings", json!([field(&json!({ "later": 1 }))])),
    ] {
        assert!(matches!(field_of, Err(ManifestError::NewerApp(_))));
    }
    let later = with("settings", json!([field(&json!({ "kind": "colour" }))]));
    assert_eq!(later, Err(ManifestError::NewerApp("port".to_owned())));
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
