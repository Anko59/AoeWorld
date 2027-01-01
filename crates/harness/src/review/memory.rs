//! What the last review of a branch found, so that the next one checks the fixes instead of
//! reading the whole change afresh. Blind repeats found new edge cases every time: one change of
//! 31 December 2026 took 71 of them.
use super::{Finding, Report};
use crate::ship::git::git;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Checks of fixes a branch gets before it must be split. Before they were dropped, 560 branches
/// needed at most three after the first review.
const CHECKS: usize = 3;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Memory {
    pub head: String,
    /// The hash of the change itself, so merging dev alone asks for no new review.
    pub patch: String,
    pub checks: usize,
    pub report: Report,
}

#[derive(Debug, PartialEq)]
pub(super) enum Plan {
    Full,
    Reuse,
    /// Check the open findings and read only what changed since this commit.
    Since(String),
}

/// The hash of what a diff without context changes, whatever dev moved around it.
pub(super) fn patch(diff: &str) -> String {
    let mut hash = blake3::Hasher::new();
    for line in diff.lines() {
        if !line.starts_with("index ") && !line.starts_with("@@ ") {
            hash.update(line.as_bytes()).update(b"\n");
        }
    }
    hash.finalize().to_hex().to_string()
}

pub(super) fn plan(memory: Option<&Memory>, patch: &str) -> Result<Plan, String> {
    let Some(memory) = memory else {
        return Ok(Plan::Full);
    };
    match (memory.report.passed(), memory.patch == patch) {
        (true, true) => Ok(Plan::Reuse),
        (false, true) => Err(format!(
            "this change has open findings, commit the fixes first:\n{}",
            memory.report.markdown()
        )),
        (false, false) if memory.checks >= CHECKS => Err(format!(
            "{CHECKS} checks of the fixes did not settle this change: split it into smaller branches"
        )),
        _ => Ok(Plan::Since(memory.head.clone())),
    }
}

impl Memory {
    pub fn open(&self) -> Vec<Finding> {
        self.report
            .findings
            .iter()
            .filter(|f| f.serious())
            .cloned()
            .collect()
    }

    pub fn next(previous: Option<&Self>, head: &str, patch: String, report: Report) -> Self {
        let checks = previous
            .filter(|memory| !memory.report.passed())
            .map_or(0, |memory| memory.checks + 1);
        Self {
            head: head.to_owned(),
            patch,
            checks,
            report,
        }
    }

    /// The stored review, unless its commit is gone.
    pub fn load(root: &Path, branch: &str) -> Result<Option<Self>, String> {
        let path = path(root, branch)?;
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        let memory: Self =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let commit = format!("{}^{{commit}}", memory.head);
        Ok(git(root, &["cat-file", "-e", &commit])
            .is_ok()
            .then_some(memory))
    }

    pub fn save(&self, root: &Path, branch: &str) -> Result<(), String> {
        let path = path(root, branch)?;
        let text = serde_json::to_string(self).map_err(|e| e.to_string())?;
        fs::create_dir_all(path.parent().unwrap_or(root))
            .and_then(|()| fs::write(&path, text))
            .map_err(|e| format!("{}: {e}", path.display()))
    }
}

fn path(root: &Path, branch: &str) -> Result<PathBuf, String> {
    let name = blake3::hash(branch.as_bytes());
    Ok(crate::hooks::common_directory(root)
        .map_err(|e| e.to_string())?
        .join(format!("aoe-ship/reviews/last-{name}.json")))
}
