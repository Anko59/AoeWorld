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

/// Whether `origin` has the branch: an answer from `origin`, never a guess. A
/// failed read is an error, so a network fault cannot pass for an absent
/// branch and start an empty history or deploy an empty site.
fn on_origin(root: &Path) -> Result<bool> {
    let refs = git(root, &["ls-remote", "--heads", "origin", BRANCH])?;
    Ok(!refs.trim().is_empty())
}

/// Checks out `site-data` from `origin` into `data`. When `origin` answers
/// that it has no such branch, the collector (`new_allowed`) starts it empty
/// (orphan); the Pages job refuses, so it never deploys an empty site.
pub(crate) fn checkout(root: &Path, data: &Path, new_allowed: bool) -> Result<()> {
    let fetched = on_origin(root)?;
    if fetched {
        let refspec = format!("+refs/heads/{BRANCH}:refs/remotes/origin/{BRANCH}");
        git(root, &["fetch", "--quiet", "origin", &refspec])?;
    } else if !new_allowed {
        return Err(format!(
            "origin has no {BRANCH} branch yet; nothing to build"
        ));
    }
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
