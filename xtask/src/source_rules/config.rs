use std::collections::BTreeSet;
use std::path::Path;

use anyhow::Result;

use crate::finding::Finding;
use crate::structured::{self, strings};

pub(crate) const GENERATED_PATH: &str = "quality/generated.toml";

pub(crate) struct Generated {
    paths: Vec<String>,
}

impl Generated {
    pub(crate) fn load(root: &Path) -> Result<Self> {
        let value = structured::load(root, GENERATED_PATH)?;
        Ok(Self {
            paths: strings(&value, "/paths"),
        })
    }

    pub(crate) fn contains(&self, path: &str) -> bool {
        self.paths.iter().any(|known| known == path)
    }

    pub(crate) fn check(&self, root: &Path, files: &[String]) -> Result<Vec<Finding>> {
        let mut found: Vec<Finding> = self
            .paths
            .iter()
            .filter(|path| !files.contains(path))
            .map(|path| {
                Finding::file(
                    GENERATED_PATH,
                    "generated-list",
                    format!("{path} is not in the repository"),
                )
            })
            .collect();
        let expected: BTreeSet<String> = self.paths.iter().cloned().collect();
        let biome = structured::load(root, "biome.json")?;
        let negations = strings(&biome, "/files/includes")
            .into_iter()
            .filter_map(|entry| entry.strip_prefix('!').map(str::to_owned))
            .collect();
        found.extend(mismatch("biome.json", &expected, &negations));
        let fallow = structured::load(root, "ui/.fallowrc.json")?;
        let ui_expected = self
            .paths
            .iter()
            .filter_map(|path| path.strip_prefix("ui/"))
            .map(str::to_owned)
            .collect();
        let ignored = strings(&fallow, "/ignorePatterns").into_iter().collect();
        found.extend(mismatch("ui/.fallowrc.json", &ui_expected, &ignored));
        let jscpd: BTreeSet<String> = strings(&structured::load(root, ".jscpd.json")?, "/ignore")
            .into_iter()
            .collect();
        if !expected.is_subset(&jscpd) {
            let message = format!("ignore must contain every path of {GENERATED_PATH}");
            found.push(Finding::file(".jscpd.json", "generated-list", message));
        }
        Ok(found)
    }
}

fn mismatch(path: &str, expected: &BTreeSet<String>, actual: &BTreeSet<String>) -> Option<Finding> {
    (expected != actual).then(|| {
        Finding::file(
            path,
            "generated-list",
            format!("exclusions {actual:?} differ from {GENERATED_PATH} {expected:?}"),
        )
    })
}
