use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result};

use crate::flag_value;

#[cfg(test)]
mod tests;

const USAGE: &str = "usage: cargo xtask fuzz --shard <n>/<of> --seconds <total>";

pub(crate) fn run(root: &Path, args: &[String]) -> Result<bool> {
    let dir = root.join("fuzz");
    let targets = targets(&dir)?;
    let (shard, of) = flag_value(args, "--shard")
        .and_then(|value| value.split_once('/'))
        .context(USAGE)?;
    let seconds: usize = flag_value(args, "--seconds").context(USAGE)?.parse()?;
    let mine = shard_of(&targets, shard.parse()?, of.parse()?);
    let each = seconds / mine.len().max(1);
    let limit = format!("-max_total_time={each}");
    let mut green = true;
    for target in &mine {
        println!("fuzz: {target}");
        let status = Command::new("cargo")
            .args([
                "fuzz",
                "run",
                target,
                &format!("corpus/{target}"),
                "--",
                &limit,
            ])
            .current_dir(&dir)
            .env_remove("RUSTUP_TOOLCHAIN")
            .status()
            .context("running cargo fuzz")?;
        green &= status.success();
    }
    Ok(green)
}

fn targets(dir: &Path) -> Result<Vec<String>> {
    let mut names: Vec<String> = std::fs::read_dir(dir.join("fuzz_targets"))
        .context("reading fuzz/fuzz_targets")?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let rust = path.extension().is_some_and(|extension| extension == "rs");
            rust.then(|| path.file_stem()?.to_str().map(str::to_owned))
                .flatten()
        })
        .collect();
    names.sort();
    Ok(names)
}

fn shard_of(targets: &[String], shard: usize, of: usize) -> Vec<String> {
    targets
        .iter()
        .enumerate()
        .filter(|(index, _)| of > 0 && index % of + 1 == shard)
        .map(|(_, target)| target.clone())
        .collect()
}
