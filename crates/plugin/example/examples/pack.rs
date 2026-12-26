#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write as _;

    use mivia_plugin_host::{Manifest, pack};
    use mivia_testkit::update::{TEST_UPDATE_KEY_A, trusted_comment};

    let mut args = std::env::args().skip(1);
    let (Some(source), Some(package)) = (args.next(), args.next()) else {
        return Err("usage: pack <folder with plugin.json> <package>".into());
    };
    let source = std::path::Path::new(&source);
    let manifest: Manifest = serde_json::from_slice(&std::fs::read(source.join("plugin.json"))?)?;
    pack(manifest, source, package.as_ref(), |bytes, version| {
        TEST_UPDATE_KEY_A
            .sign(bytes, &trusted_comment(Some(version)))
            .ok_or_else(|| std::io::Error::other("signing failed"))
    })?;
    let key = TEST_UPDATE_KEY_A.public().ok_or("no test key")?;
    writeln!(
        std::io::stdout(),
        "Start a development version of the app with:\n$env:MIVIA_PLUGIN_KEY = '{key}'"
    )?;
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
