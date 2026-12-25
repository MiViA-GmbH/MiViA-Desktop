use std::path::PathBuf;

const PROTO: &str = "proto/mivia/plugin/v1/plugin.proto";
const GENERATED: &str = "mivia.plugin.v1.rs";
const LINT_SCOPE: &str = "#[allow(unreachable_pub, unused_qualifications, unused_lifetimes, redundant_lifetimes, let_underscore_drop, clippy::all, clippy::pedantic, clippy::nursery, clippy::restriction)]";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rerun-if-changed={PROTO}");
    let files = protox::compile([PROTO], ["proto"])?;
    tonic_prost_build::configure()
        .generate_default_stubs(true)
        .compile_fds(files)?;
    let out = PathBuf::from(std::env::var("OUT_DIR")?);
    let code = std::fs::read_to_string(out.join(GENERATED))?;
    std::fs::write(
        out.join("codegen.rs"),
        format!("{LINT_SCOPE}\npub mod v1 {{\n{code}\n}}\n"),
    )?;
    Ok(())
}
