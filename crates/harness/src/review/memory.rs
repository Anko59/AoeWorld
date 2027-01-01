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
    /// Empty once the branch was rewritten: then the whole change is read again.
    pub head: String,
    /// The title and description that were reviewed.
    pub text: String,
    pub checks: usize,
    pub report: Report,
}

#[derive(Debug, PartialEq)]
pub(super) enum Plan {
    Full,
    /// Check the open findings and read only what changed since this commit.
    Since(String),
}

pub(super) fn plan(memory: Option<&Memory>, head: &str, text: &str) -> Result<Plan, String> {
    let Some(memory) = memory else {
        return Ok(Plan::Full);
    };
    match (
        memory.report.passed(),
        memory.head == head && memory.text == text,
    ) {
        (false, _) if memory.checks >= CHECKS => Err(format!(
            "{CHECKS} checks of the fixes did not settle this change: split it into smaller branches"
        )),
        (false, true) => Err(format!(
            "this change has open findings, commit the fixes first:\n{}",
            memory.report.markdown()
        )),
        _ if memory.head.is_empty() => Ok(Plan::Full),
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

    pub fn next(previous: Option<&Self>, head: &str, text: &str, report: Report) -> Self {
        let checks = previous
            .filter(|memory| !memory.report.passed())
            .map_or(0, |memory| memory.checks + 1);
        Self {
            head: head.to_owned(),
            text: text.to_owned(),
            checks,
            report,
        }
    }

    pub fn load(root: &Path, branch: &str) -> Result<Option<Self>, String> {
        let path = path(root, branch)?;
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        let mut memory: Self =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        if git(root, &["merge-base", "--is-ancestor", &memory.head, "HEAD"]).is_err() {
            memory.head.clear();
        }
        Ok(Some(memory))
    }

    pub fn save(&self, root: &Path, branch: &str) -> Result<(), String> {
        let path = path(root, branch)?;
        let text = serde_json::to_string(self).map_err(|e| e.to_string())?;
        fs::create_dir_all(path.parent().unwrap_or(root))
            .and_then(|()| fs::write(path.with_extension("new"), text))
            .and_then(|()| fs::rename(path.with_extension("new"), &path))
            .map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// One review of a branch at a time: held until the returned file is dropped.
pub(super) fn hold(root: &Path, branch: &str) -> Result<fs::File, String> {
    let path = path(root, branch)?.with_extension("lock");
    let lock = || {
        fs::create_dir_all(path.parent().unwrap_or(root))?;
        let file = fs::File::create(&path)?;
        file.lock().map(|()| file)
    };
    lock().map_err(|e: std::io::Error| format!("{}: {e}", path.display()))
}

fn path(root: &Path, branch: &str) -> Result<PathBuf, String> {
    let name = blake3::hash(branch.as_bytes());
    // A checkout judges itself with its own rules: what it decides never counts for dev's judge.
    let checkout = std::env::var("SHIP_DRAFT").is_ok_and(|draft| draft == "checkout");
    let judge = if checkout { "checkout" } else { "last" };
    Ok(crate::hooks::common_directory(root)
        .map_err(|e| e.to_string())?
        .join(format!("aoe-ship/reviews/{judge}-{name}.json")))
}
