use std::path::Path;

use anyhow::{Context, Result};
use sqlformat::{FormatOptions, Indent, QueryParams, format};

use crate::repo;

const FOLDER: &str = "crates/adapters/store/src/";

fn formatted(sql: &str) -> String {
    let options = FormatOptions {
        indent: Indent::Tabs,
        ..FormatOptions::default()
    };
    format(sql, &QueryParams::None, &options) + "\n"
}

pub(crate) fn run(root: &Path, args: &[String]) -> Result<bool> {
    let write = args.iter().any(|arg| arg == "--write");
    let mut clean = true;
    for path in repo::files(root)? {
        if !path.starts_with(FOLDER) || repo::extension(&path) != "sql" {
            continue;
        }
        let sql = repo::read(root, &path)?;
        let wanted = formatted(&sql);
        if sql == wanted {
            continue;
        }
        if write {
            std::fs::write(root.join(&path), wanted).with_context(|| format!("writing {path}"))?;
        } else {
            println!("{path}: run `pnpm fix`");
            clean = false;
        }
    }
    Ok(clean)
}

#[cfg(test)]
mod tests {
    use super::formatted;

    #[test]
    fn a_formatted_query_stays_as_it_is() {
        let once = formatted("SELECT id, name FROM batch WHERE id = ?1 AND state = 'done'");
        assert_eq!(
            once,
            "SELECT\n\tid,\n\tname\nFROM\n\tbatch\nWHERE\n\tid = ?1\n\tAND state = 'done'\n"
        );
        assert_eq!(formatted(&once), once);
    }
}
