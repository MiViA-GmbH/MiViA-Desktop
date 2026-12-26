use std::path::{Path, PathBuf};

use mivia_plugin_host::{Manifest, Place, PluginStore, Trust, pack};
use mivia_plugin_sdk::Capability;
use mivia_testkit::update::{TEST_UPDATE_KEY_A, trusted_comment};

pub(crate) fn place(dir: &Path) -> Place {
    Place {
        data_dir: dir.join("data"),
        inbox_dir: dir.join("inbox"),
        outbox_dir: dir.join("outbox"),
        language: "en".to_owned(),
    }
}

pub(crate) fn store(dir: &Path) -> PluginStore {
    let trust = Trust {
        key: TEST_UPDATE_KEY_A.public().unwrap(),
        authenticode: false,
    };
    PluginStore::new(dir.join("plugins"), trust, Capability::ALL)
}

pub(crate) fn packed(dir: &Path, manifest: Manifest, exe: &str) -> PathBuf {
    let source = dir.join("source");
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
    std::fs::create_dir_all(source.join("ui")).unwrap();
    std::fs::copy(exe, source.join(&manifest.exe)).unwrap();
    for page in std::fs::read_dir(ui).unwrap() {
        let page = page.unwrap();
        std::fs::copy(page.path(), source.join("ui").join(page.file_name())).unwrap();
    }
    let package = dir.join(format!("{}-{}.mivia-plugin", manifest.id, manifest.version));
    pack(manifest, &source, &package, |bytes, version| {
        TEST_UPDATE_KEY_A
            .sign(bytes, &trusted_comment(Some(version)))
            .ok_or_else(|| std::io::Error::other("signing failed"))
    })
    .unwrap();
    package
}
