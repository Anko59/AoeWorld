//! The few Git facts `ship` needs, each from one plain `git` call.
use std::{path::Path, process::Command};
pub(crate) mod alias;
pub(crate) type Result<T> = std::result::Result<T, String>;

pub(crate) fn git(root: &Path, args: &[&str]) -> Result<String> {
    Ok(git_raw(root, args)?.trim().to_owned())
}

/// `git` output as it is, untrimmed: for `-z` lists, where a leading space
/// belongs to the first path.
pub(crate) fn git_raw(root: &Path, args: &[&str]) -> Result<String> {
    let mut command = Command::new("git");
    command.arg("-C").arg(root).args(args);
    if matches!(args.first(), Some(&"fetch" | &"push" | &"ls-remote")) {
        super::github::account::git(&mut command);
    }
    let output = command.output().map_err(|e| format!("git: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// The branches no agent pushes: they move only by merging a pull request.
pub(crate) fn protected(branch: &str) -> bool {
    matches!(branch, "dev" | "main") || branch.starts_with("release/")
}

/// The commit and the branch it is on; refuses what cannot ship.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Subject {
    pub(crate) head: String,
    pub(crate) branch: String,
}

/// The checked-out branch from its full ref: `--short` can answer
/// `heads/<name>` when a tag or remote ref shares the name.
pub(crate) fn branch(root: &Path) -> Result<String> {
    let full = git(root, &["symbolic-ref", "--quiet", "HEAD"])
        .map_err(|_| "HEAD is detached; ship from a feature branch".to_owned())?;
    full.strip_prefix("refs/heads/")
        .map(str::to_owned)
        .ok_or_else(|| format!("HEAD points at {full}, not a branch"))
}

/// `origin`'s URL, with an SSH host alias resolved to its host name.
fn origin_url(root: &Path) -> Result<String> {
    let url = git(root, &["remote", "get-url", "origin"])?;
    Ok(alias::resolve(&url, alias::ssh_hostname))
}

/// `owner/name` of `origin` on GitHub, so the pull request targets the
/// repository the branch is pushed to, whatever other remotes exist.
pub(crate) fn origin_repository(root: &Path) -> Result<String> {
    let url = origin_url(root)?;
    let path = url
        .strip_prefix("git@github.com:")
        .or_else(|| url.strip_prefix("https://github.com/"))
        .or_else(|| url.strip_prefix("ssh://git@github.com/"))
        .ok_or_else(|| format!("origin is not a GitHub repository: {url}"))?;
    let path = path.trim_end_matches('/').trim_end_matches(".git");
    match path.split('/').collect::<Vec<_>>().as_slice() {
        [owner, name] if !owner.is_empty() && !name.is_empty() => Ok(path.to_owned()),
        _ => Err(format!("origin is not a GitHub repository: {url}")),
    }
}

/// GitHub host and repository path encoded by origin, for host-qualified gh calls.
pub(crate) fn origin_host_repository(root: &Path) -> Result<(String, String)> {
    let url = origin_url(root)?;
    let (host, path) = if let Some((user_host, path)) = url.split_once(':') {
        if user_host.contains('@') && !user_host.contains('/') {
            (
                user_host.rsplit('@').next().unwrap_or_default().to_owned(),
                path.to_owned(),
            )
        } else {
            let parsed = url::Url::parse(&url)
                .map_err(|_| format!("origin is not a GitHub repository: {url}"))?;
            (
                parsed.host_str().unwrap_or_default().to_owned(),
                parsed.path().trim_start_matches('/').to_owned(),
            )
        }
    } else {
        let parsed = url::Url::parse(&url)
            .map_err(|_| format!("origin is not a GitHub repository: {url}"))?;
        (
            parsed.host_str().unwrap_or_default().to_owned(),
            parsed.path().trim_start_matches('/').to_owned(),
        )
    };
    let path = path.trim_end_matches('/').trim_end_matches(".git");
    match (host, path.split('/').collect::<Vec<_>>().as_slice()) {
        (host, [owner, name]) if !host.is_empty() && !owner.is_empty() && !name.is_empty() => {
            Ok((host.to_owned(), format!("{owner}/{name}")))
        }
        _ => Err(format!("origin is not a GitHub repository: {url}")),
    }
}

pub(crate) fn subject(root: &Path) -> Result<Subject> {
    let dirty = git(
        root,
        &["status", "--porcelain=v1", "--untracked-files=normal"],
    )?;
    if !dirty.is_empty() {
        return Err("commit first: the tree has uncommitted or untracked changes".into());
    }
    let branch = branch(root)?;
    if protected(&branch) {
        return Err(format!(
            "`{branch}` moves only by merging a pull request; ship from a feature branch"
        ));
    }
    Ok(Subject {
        head: git(root, &["rev-parse", "HEAD"])?,
        branch,
    })
}

pub(crate) fn base(root: &Path, base: &str, fetch: bool) -> Result<(String, String)> {
    if fetch {
        git(root, &["fetch", "--quiet", "origin", base])?;
    }
    let tip = git(root, &["rev-parse", &format!("refs/remotes/origin/{base}")])?;
    let ancestor = git(root, &["merge-base", &tip, "HEAD"])?;
    Ok((tip, ancestor))
}
