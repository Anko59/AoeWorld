//! The few Git facts `ship` needs, each from one plain `git` call.
use std::{path::Path, process::Command};
pub(crate) mod alias;
pub(super) mod lease;
mod own_push;
mod patch;
pub(super) mod publish;
pub(crate) mod remote;

pub(crate) type Result<T> = std::result::Result<T, String>;

pub(crate) fn git(root: &Path, args: &[&str]) -> Result<String> {
    Ok(git_raw(root, args)?.trim().to_owned())
}

/// `git` output as it is, untrimmed: for `-z` lists, where a leading space
/// belongs to the first path.
pub(crate) fn git_raw(root: &Path, args: &[&str]) -> Result<String> {
    let mut command = Command::new("git");
    command.arg("-C").arg(root).args(args);
    if matches!(args.first(), Some(&"rebase" | &"push")) {
        super::lock::prepare_command(root, &mut command).map_err(|e| e.to_string())?;
    }
    if matches!(args.first(), Some(&"fetch" | &"push" | &"ls-remote")) {
        super::github::account::git(&mut command);
    }
    let output = if matches!(args.first(), Some(&"fetch" | &"push")) {
        remote::output(&mut command)?
    } else {
        command.output().map_err(|e| format!("git: {e}"))?
    };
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

/// The commit, its tree and the branch it is on; refuses what cannot ship.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Subject {
    pub(crate) head: String,
    pub(crate) tree: String,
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
        return Err(
            "commit first: evidence is for a commit, and the tree has uncommitted or untracked changes"
                .into(),
        );
    }
    subject_with_changes(root)
}

/// The subject of a branch whose tree may hold changes the caller accounts for.
pub(crate) fn subject_with_changes(root: &Path) -> Result<Subject> {
    let branch = branch(root)?;
    if protected(&branch) {
        return Err(format!(
            "`{branch}` moves only by merging a pull request; ship from a feature branch"
        ));
    }
    Ok(Subject {
        head: git(root, &["rev-parse", "HEAD"])?,
        tree: git(root, &["rev-parse", "HEAD^{tree}"])?,
        branch,
    })
}

/// The selected full ref (origin or an explicit local parent), or the pinned
/// commit, and its merge base with HEAD. Policy always fetches origin/dev.
pub(crate) fn base(root: &Path, base: &str, fetch: bool) -> Result<(String, String)> {
    let (remote, merge_base) = ship_base(root, base, fetch)?;
    if crate::review::base::is_local(base) && merge_base != remote {
        return Err(format!(
            "rebase the child onto local parent `{base}` before reviewing it"
        ));
    }
    Ok((remote, merge_base))
}

/// Shipping can bring a child onto its local parent before judging it.
pub(super) fn ship_base(root: &Path, base: &str, fetch: bool) -> Result<(String, String)> {
    if fetch {
        // Review policy always comes from origin/dev, so a stacked base
        // fetches dev too.
        let mut args = vec!["fetch", "--quiet", "origin", "dev"];
        if base != "dev"
            && !crate::review::base::is_local(base)
            && !crate::review::base::is_pinned(base)
        {
            args.push(base);
        }
        git(root, &args)?;
    }
    let remote = git(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &format!("{}^{{commit}}", crate::review::base::reference(base)),
        ],
    )
    .map_err(|_| format!("{} is missing", crate::review::base::reference(base)))?;
    let merge_base = git(root, &["merge-base", &remote, "HEAD"])?;
    Ok((remote, merge_base))
}

/// SHA-256 of the exact changed hunk bytes, paths, modes and binary identities
/// relative to the selected base. Both identities are recomputed from Git, never
/// trusted from report data.
pub(crate) fn change_fingerprint(
    root: &Path,
    base: &str,
    commit: &str,
) -> Result<(String, String)> {
    change_fingerprint_from(root, &crate::review::base::reference(base), commit)
}

/// The same fingerprint against a recorded base commit, independent of moving refs.
pub(crate) fn change_fingerprint_from(
    root: &Path,
    base: &str,
    commit: &str,
) -> Result<(String, String)> {
    let (merge_base, raw) = change_identity_from(root, base, commit)?;
    use sha2::Digest as _;
    let fingerprint = sha2::Sha256::digest(&raw)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    Ok((merge_base, fingerprint))
}

/// The patch identity of `from..to` itself, no merge base computed: the
/// revert lane compares a branch with the inverse of a merge commit.
pub(crate) fn patch_identity(root: &Path, from: &str, to: &str) -> Result<Vec<u8>> {
    patch::identity(root, from, to)
}

/// Canonical patch identity: context and offsets are ignored, changed bytes
/// are exact. Paths may contain arbitrary bytes and must never be decoded.
pub(crate) fn change_identity(root: &Path, base: &str, commit: &str) -> Result<(String, Vec<u8>)> {
    change_identity_from(root, &crate::review::base::reference(base), commit)
}

/// Patch identity against a recorded base commit; Git recomputes its merge base.
pub(crate) fn change_identity_from(
    root: &Path,
    base: &str,
    commit: &str,
) -> Result<(String, Vec<u8>)> {
    let base = git(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &format!("{base}^{{commit}}"),
        ],
    )?;
    let commit = git(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &format!("{commit}^{{commit}}"),
        ],
    )?;
    let merge_base = git(root, &["merge-base", &base, &commit])?;
    let identity = patch::identity(root, &merge_base, &commit)?;
    Ok((merge_base, identity))
}

/// The files that differ between `merge_base` and HEAD, unquoted (`-z`), so
/// any file name comes back exactly as Git stores it.
pub(crate) fn changed(root: &Path, merge_base: &str) -> Result<Vec<String>> {
    changed_between(root, merge_base, "HEAD")
}

pub(crate) fn changed_between(root: &Path, from: &str, to: &str) -> Result<Vec<String>> {
    Ok(git(
        root,
        &["diff", "--no-renames", "--name-only", "-z", from, to, "--"],
    )?
    .split('\0')
    .filter(|name| !name.is_empty())
    .map(str::to_owned)
    .collect())
}
