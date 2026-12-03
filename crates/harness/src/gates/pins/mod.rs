//! Data pins: checks that only read the repository's tracked files and its data files
//! (`gates/`, `.github/`), take about a second and compile nothing.
//!
//! They used to be harness unit tests, which fail in CI after 20 minutes. Now the light gates run
//! them (`make docs-check`: the stop hook, the commit hook, `make preflight-light`), and the unit
//! tests of the harness still call the same functions.
//!
//! A light gate runs dev's judge, not the build of the branch: nothing here is embedded at
//! compile time. Every input is read from the checkout at run time, so a branch that adds a file
//! together with its rule passes, and a file without a rule is refused.
mod rules;
mod workflow;

use super::{registry::Registry, select::Rules};
use std::{error::Error, path::Path, process::Command};
#[cfg(test)]
pub(crate) use workflow::job as workflow_job;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Run every pin on the checkout at `root`: the problems of all of them, one instruction each.
pub(crate) fn check(root: &Path) -> Result<()> {
    let problems = problems(root)?;
    if problems.is_empty() {
        return Ok(());
    }
    Err(format!("data pins failed:\n{}", problems.join("\n")).into())
}

pub(crate) fn problems(root: &Path) -> Result<Vec<String>> {
    let mut problems = unruled_paths(root)?;
    problems.extend(e2e_tiers(root)?);
    problems.extend(registry_jobs(root)?);
    problems.extend(nightly_cadence(root)?);
    Ok(problems)
}

fn load(root: &Path) -> Result<(Registry, Rules)> {
    let registry = Registry::load(root)?;
    let rules = Rules::load(root, &registry)?;
    Ok((registry, rules))
}

/// Every tracked path has a rule in `gates/ci-rules.json`.
pub(crate) fn unruled_paths(root: &Path) -> Result<Vec<String>> {
    let (_, rules) = load(root)?;
    rules::unruled(root, &rules, &tracked(root)?)
}

/// Every e2e spec is in exactly one tier of `gates/e2e-tiers.json` and every listed path exists.
pub(crate) fn e2e_tiers(root: &Path) -> Result<Vec<String>> {
    Ok(load(root)?.1.e2e.disk_problems())
}

/// Every job of the registry is a job of `ci.yml` that the aggregate requires.
pub(crate) fn registry_jobs(root: &Path) -> Result<Vec<String>> {
    Ok(workflow::registry_jobs(
        &Registry::load(root)?,
        &read(root, workflow::CI)?,
    ))
}

/// The nightly cadence lists exactly the gates `nightly.yml` runs.
pub(crate) fn nightly_cadence(root: &Path) -> Result<Vec<String>> {
    Ok(workflow::nightly_cadence(
        &Registry::load(root)?,
        &read(root, workflow::NIGHTLY)?,
    ))
}

fn read(root: &Path, path: &str) -> Result<String> {
    std::fs::read_to_string(root.join(path)).map_err(|e| format!("{path}: {e}").into())
}

/// The tracked paths, plus the untracked ones git does not ignore: a file an agent just created
/// is judged before it is staged.
fn tracked(root: &Path) -> Result<Vec<String>> {
    let output = Command::new("git")
        .current_dir(root)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "git ls-files failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    let mut paths: Vec<String> = String::from_utf8(output.stdout)?
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect();
    paths.sort();
    paths.dedup();
    Ok(paths)
}

#[cfg(test)]
mod tests;
