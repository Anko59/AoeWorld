//! A stage job builds its base in a private detached worktree. Only the
//! job that created it may remove it. Worktrees outside the container
//! can appear missing to Git, so never prune the repository here.
use super::{BoxError, Run, Runner, cache, cached, git, home, short, store};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(super) struct Checkout {
    repo: PathBuf,
    dir: tempfile::TempDir,
}

impl Checkout {
    pub(super) fn new(repo: &Path, home: &Path, revision: &str) -> Result<Self, BoxError> {
        fs::create_dir_all(home)?;
        let dir = tempfile::Builder::new().prefix("base-").tempdir_in(home)?;
        git(
            repo,
            &[
                "worktree",
                "add",
                "--detach",
                dir.path().to_str().ok_or("invalid scratch path")?,
                revision,
            ],
        )?;
        Ok(Self {
            repo: repo.to_owned(),
            dir,
        })
    }

    pub(super) fn path(&self) -> &Path {
        self.dir.path()
    }
}

impl Drop for Checkout {
    fn drop(&mut self) {
        if let Err(error) = git(
            &self.repo,
            &[
                "worktree",
                "remove",
                "--force",
                &self.path().to_string_lossy(),
            ],
        ) {
            eprintln!("game score: {error}");
        }
    }
}

/// The merge base's numbers: the entry of its game state, or a build and a run. A base that
/// cannot be built is a line, not an error: the branch's numbers are still worth showing.
pub(super) fn side(
    run: &Run,
    runner: &dyn Runner,
    base: &str,
    key: &str,
    notes: &mut Vec<String>,
) -> Option<Value> {
    let started = std::time::Instant::now();
    let results = home::results(&run.home);
    let entry = cache::load(&results, key).or_else(|| {
        if runner.look_again(run, base, key) {
            cache::load(&results, key)
        } else {
            None
        }
    });
    if let Some(entry) = entry {
        return Some(cached("merge base", entry, notes, started));
    }
    match runner.play_base(run) {
        Ok(report) => {
            super::timing("merge base", &report, key, notes);
            store(run, key, base, &report);
            notes.push(format!("merge base: cache miss, played {}", short(base)));
            Some(report)
        }
        Err(error) => {
            notes.push(format!(
                "merge base: not available (the merge base {} could not be played: {error})",
                short(base)
            ));
            None
        }
    }
}

#[cfg(test)]
#[path = "tests/base.rs"]
mod tests;
