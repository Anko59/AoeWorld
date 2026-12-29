//! Dependabot sweep, using the trusted manifest and author list.
use serde::Deserialize;
use std::path::Path;

pub(crate) mod bump;
#[cfg(test)]
#[path = "tests/bump.rs"]
mod tests;

#[derive(Deserialize)]
pub(crate) struct Rules {
    instruction_files: Vec<String>,
    instruction_names: Vec<String>,
    harness_prefixes: Vec<String>,
    pub(crate) manifest_names: Vec<String>,
    pub(crate) bot_authors: Vec<String>,
}

impl Rules {
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let rules: Self =
            serde_json::from_str(text).map_err(|e| format!("gates/lanes.json: {e}"))?;
        Ok(rules)
    }

    /// Read only the trusted copy on origin/dev.
    pub(crate) fn load(root: &Path) -> Result<Self, String> {
        Self::parse(&crate::ship::git::git(
            root,
            &["show", "refs/remotes/origin/dev:gates/lanes.json"],
        )?)
    }

    fn name_of(path: &str) -> &str {
        path.rsplit('/').next().unwrap_or(path)
    }

    fn matches(prefixes: &[String], path: &str) -> bool {
        prefixes.iter().any(|p| {
            if p.ends_with('/') {
                path.starts_with(p.as_str())
            } else {
                path == p
            }
        })
    }

    fn instruction(&self, path: &str) -> bool {
        self.instruction_names
            .iter()
            .any(|n| n == Self::name_of(path))
            || Self::matches(&self.instruction_files, path)
    }

    pub(crate) fn harness(&self, path: &str) -> bool {
        self.instruction(path) || Self::matches(&self.harness_prefixes, path)
    }

    fn manifest(&self, path: &str) -> bool {
        self.manifest_names.iter().any(|n| n == Self::name_of(path))
    }
}

/// `make bump-sweep` (docs/lanes.md#bot-bump): the rules of `origin/dev` and
/// `gh` with the selected account.
pub(crate) fn sweep(root: &Path) -> Result<(), String> {
    let rules = Rules::load(root)?;
    let repository = crate::ship::git::origin_repository(root).map_err(|e| e.to_string())?;
    let gh = |args: &[&str]| -> Result<serde_json::Value, String> {
        let text = crate::ship::gh(root, args).map_err(|e| e.to_string())?;
        // `pr comment` and `pr merge` print text, not JSON.
        Ok(serde_json::from_str(&text).unwrap_or(serde_json::Value::Null))
    };
    bump::sweep(&rules, &repository, &gh)
}
