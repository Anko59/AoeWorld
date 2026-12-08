//! The `site-data` branch: an orphan branch that only the collector job writes
//! (`.github/workflows/site.yml`, one run at a time, never for a pull request).
//! It is checked out in its own worktree, committed and pushed by name; a push
//! that is not a fast-forward fails, and the next run starts again from the
//! branch as it is on GitHub.
use super::Result;
use std::path::Path;

pub(crate) const BRANCH: &str = "site-data";

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    crate::ship::git::git(dir, args).map_err(|e| e.to_string())
}

/// Checks out `site-data` from `origin` into `data`, or starts it empty
/// (orphan) when `origin` has no such branch yet.
pub(crate) fn checkout(root: &Path, data: &Path) -> Result<()> {
    let refspec = format!("+refs/heads/{BRANCH}:refs/remotes/origin/{BRANCH}");
    let fetched = git(root, &["fetch", "--quiet", "origin", &refspec]).is_ok();
    let target = data.to_string_lossy().into_owned();
    let _ = git(root, &["worktree", "remove", "--force", &target]);
    let _ = std::fs::remove_dir_all(data);
    if fetched {
        git(
            root,
            &[
                "worktree",
                "add",
                "--force",
                "-B",
                BRANCH,
                &target,
                &format!("origin/{BRANCH}"),
            ],
        )?;
    } else {
        git(root, &["worktree", "add", "--force", "--detach", &target])?;
        git(data, &["checkout", "--quiet", "--orphan", BRANCH])?;
        git(
            data,
            &["rm", "-r", "--quiet", "--force", "--ignore-unmatch", "."],
        )?;
        git(data, &["clean", "-fdxq"])?;
    }
    Ok(())
}

/// Commits the history files and pushes `site-data`; nothing to commit is a success.
pub(crate) fn publish(data: &Path, message: &str) -> Result<bool> {
    git(data, &["add", "--", "data"])?;
    if git(data, &["diff", "--cached", "--quiet"]).is_ok() {
        return Ok(false);
    }
    let identity = [
        ("GIT_AUTHOR_NAME", "aoe-site-collector"),
        (
            "GIT_AUTHOR_EMAIL",
            "41898282+github-actions[bot]@users.noreply.github.com",
        ),
        ("GIT_COMMITTER_NAME", "aoe-site-collector"),
        (
            "GIT_COMMITTER_EMAIL",
            "41898282+github-actions[bot]@users.noreply.github.com",
        ),
    ];
    let status = std::process::Command::new("git")
        .current_dir(data)
        .envs(identity)
        .args(["commit", "--quiet", "-m", message])
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("git commit of the history failed".into());
    }
    git(
        data,
        &[
            "push",
            "--quiet",
            "origin",
            &format!("HEAD:refs/heads/{BRANCH}"),
        ],
    )?;
    Ok(true)
}
