//! Every tracked path has a selection rule in `gates/ci-rules.json`.
use super::Result;
use crate::gates::select::Rules;
use std::{collections::BTreeSet, fs, path::Path};

/// The directories that own a path for the selection: the workspace members of the root manifest
/// and the crates outside the workspace. Read from the checkout, so `cargo metadata` is not needed.
fn crate_dirs(root: &Path, rules: &Rules) -> Result<Vec<String>> {
    let manifest: toml::Table = fs::read_to_string(root.join("Cargo.toml"))?.parse()?;
    let mut dirs: Vec<String> = manifest
        .get("workspace")
        .and_then(|w| w.get("members"))
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| m.as_str().map(str::to_owned))
        .collect();
    dirs.extend(rules.outside_workspace.iter().cloned());
    // A crate that no longer exists owns no path.
    dirs.retain(|dir| root.join(dir).join("Cargo.toml").is_file());
    Ok(dirs)
}

/// What the unit test and the gate share: the top-level names of the paths no rule covers.
pub(super) fn unruled_names(
    rules: &Rules,
    crates: &[String],
    tracked: &[String],
) -> BTreeSet<String> {
    let owner = |path: &str| {
        crates
            .iter()
            .find(|dir| {
                path.strip_prefix(dir.as_str())
                    .is_some_and(|r| r.starts_with('/'))
            })
            .cloned()
    };
    tracked
        .iter()
        .filter(|path| rules.is_unknown(path, owner))
        .map(|path| path.split('/').next().unwrap_or(path).to_owned())
        .collect()
}

pub(super) fn unruled(root: &Path, rules: &Rules, tracked: &[String]) -> Result<Vec<String>> {
    let unknown = unruled_names(rules, &crate_dirs(root, rules)?, tracked);
    Ok(if unknown.is_empty() {
        Vec::new()
    } else {
        vec![format!(
            "no gates/ci-rules.json rule covers these top-level paths: {unknown:?}"
        )]
    })
}
