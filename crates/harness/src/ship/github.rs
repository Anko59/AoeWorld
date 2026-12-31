use super::{Result, describe, git};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
pub(super) mod account;
pub(crate) use account::run as gh;
pub(super) fn attachable_video(path: &Path) -> bool {
    attachable(path, &["mp4", "mov", "webm"])
}

/// Code that decides what the player sees.
const DRAWN: [&str; 3] = ["crates/rendering/src/", "crates/client/src/", "web/"];

/// A change of the drawing brings a film or pictures, so that the Changes page shows it by itself.
pub(super) fn shows_itself(change: &super::levels::Change, media: usize, list: &str) -> Result<()> {
    let drawn = |part: &&super::levels::Part| {
        part.behaviour && DRAWN.iter().any(|folder| part.path.starts_with(folder))
    };
    match change.parts.iter().find(drawn) {
        Some(part) if media == 0 && list.trim() != "none" => Err(format!(
            "{} draws the game: give SHIP_VIDEO or SHIP_PICTURES (before and after). SHIP_PICTURES=none when the player sees no difference.",
            part.path
        )
        .into()),
        _ => Ok(()),
    }
}

/// The screenshots of SHIP_PICTURES, separated by spaces, or `none`.
pub(super) fn pictures(list: &str) -> Result<Vec<PathBuf>> {
    let list = if list.trim() == "none" { "" } else { list };
    list.split_whitespace()
        .map(|name| {
            let path = Path::new(name);
            if !attachable(path, &["png", "jpg", "jpeg"]) {
                return Err(format!(
                    "SHIP_PICTURES {name} must be a .png or .jpg file named with letters, digits, `.`, `_` or `-` only"
                )
                .into());
            }
            fs::canonicalize(path).map_err(|e| format!("SHIP_PICTURES {name}: {e}").into())
        })
        .collect()
}

fn attachable(path: &Path, extensions: &[&str]) -> bool {
    let safe_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| {
            !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        });
    safe_name
        && path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|e| extensions.contains(&e.to_ascii_lowercase().as_str()))
}

/// Duration and sound of a video, read by ffmpeg in the pinned browser image.
pub(super) fn probe_video(root: &Path, video: &Path) -> Result<(u32, bool)> {
    if !attachable_video(video) {
        return Err(format!(
            "SHIP_VIDEO {} must be a .mp4, .mov or .webm file named with letters, digits, `.`, `_` or `-` only",
            video.display()
        )
        .into());
    }
    let video =
        fs::canonicalize(video).map_err(|e| format!("SHIP_VIDEO {}: {e}", video.display()))?;
    let output = Command::new("make")
        .current_dir(root)
        .args(["--no-print-directory", "video-probe"])
        .env("SHIP_VIDEO", &video)
        .output()?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    describe::parse_probe(&text)
        .ok_or_else(|| super::showcase::check::probe_failure(&video, &text).into())
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pull {
    id: String,
    number: u64,
    url: String,
    head_ref_oid: String,
    base_ref_name: String,
    is_draft: bool,
    auto_merge_request: Option<serde_json::Value>,
}

fn current(root: &Path, repo: &str, branch: &str) -> Result<Option<Pull>> {
    let output = gh(
        root,
        &[
            "pr",
            "list",
            "--repo",
            repo,
            "--head",
            branch,
            "--state",
            "open",
            "--json",
            "id,number,url,headRefOid,baseRefName,isDraft,autoMergeRequest,isCrossRepository",
            "--jq",
            "map(select(.isCrossRepository == false))",
        ],
    )?;
    let mut pulls: Vec<Pull> = serde_json::from_str(&output)?;
    if pulls.len() > 1 || pulls.first().is_some_and(|p| p.base_ref_name != "dev") {
        return Err("expected at most one open pull request targeting dev".into());
    }
    Ok(pulls.pop())
}

/// An explicit old tip makes a concurrent push fail, even after a local rebase.
fn push(root: &Path, subject: &git::Subject) -> Result<(f64, String)> {
    let branch = &subject.branch;
    let reference = format!("refs/heads/{branch}");
    let mut push = Command::new("git");
    push.current_dir(root).arg("push");
    account::git(&mut push);
    if super::env("SHIP_FORCE").as_deref() == Some("1") {
        let old = git::git(
            root,
            &[
                "rev-parse",
                "--verify",
                &format!("refs/remotes/origin/{branch}"),
            ],
        )?;
        push.arg(format!("--force-with-lease={reference}:{old}"));
    }
    if std::env::var_os("GIT_SSH_COMMAND").is_none()
        && std::env::var_os("GIT_SSH").is_none()
        && git::git(root, &["config", "--get", "core.sshCommand"]).is_err()
    {
        push.env(
            "GIT_SSH_COMMAND",
            "ssh -o ServerAliveInterval=30 -o ServerAliveCountMax=40",
        );
    }
    if git::subject(root)? != *subject {
        return Err("checkout changed before push".into());
    }
    let output = push
        .args(["origin", &format!("{}:{reference}", subject.head)])
        .output()?;
    let log = String::from_utf8_lossy(&output.stderr);
    eprint!("{}{log}", String::from_utf8_lossy(&output.stdout));
    if !output.status.success() {
        return Err("could not push the reviewed feature commit".into());
    }
    let mut times = std::collections::BTreeMap::<&str, f64>::new();
    for line in log.lines() {
        if let Some((step, duration)) = line
            .strip_prefix("pre-commit ")
            .and_then(|l| l.rsplit_once(": "))
            && let Some(t) = duration
                .strip_suffix('s')
                .and_then(|n| n.parse::<f64>().ok())
        {
            let name = step.strip_prefix("phase ").unwrap_or("snapshot validation");
            *times.entry(name).or_default() += t;
        }
    }
    if times.is_empty() {
        return Err("no pre-push gate timings found".into());
    }
    let mut gates = String::new();
    for (name, t) in &times {
        gates.push_str(&format!("| {name} | PASS | {t:.3}s |\n"));
    }
    gates.push_str("| workflow-lint | PASS | — |\n");
    Ok((times.values().sum(), gates))
}

pub(super) fn publish(
    root: &Path,
    subject: &git::Subject,
    title: &str,
    render: impl FnOnce(f64, &str) -> Result<String>,
    media: &[PathBuf],
    delivery: &super::delivery::Delivery,
    draft: bool,
) -> Result<()> {
    let repo = git::origin_repository(root)?;
    let branch = &subject.branch;
    let head = &subject.head;
    crate::hooks::check(root)?;
    let existing = current(root, &repo, branch)?;
    if let Some(pr) = &existing
        && pr.auto_merge_request.is_some()
    {
        gh(
            root,
            &["pr", "merge", &pr.url, "--repo", &repo, "--disable-auto"],
        )?;
    }
    let (seconds, gates) = push(root, subject)?;
    let body = render(seconds, &gates)?;
    if body.chars().count() > 65_536 {
        return Err("rendered description exceeds GitHub's limit".into());
    }
    let file = tempfile::NamedTempFile::new()?;
    fs::write(file.path(), &body)?;
    let path = file.path().to_str().ok_or("non-UTF8 temp path")?;
    if let Some(pr) = existing {
        if draft && !pr.is_draft {
            gh(root, &["pr", "ready", &pr.url, "--repo", &repo, "--undo"])?;
        }
        gh(
            root,
            &[
                "api",
                "--method",
                "PATCH",
                &format!("repos/{repo}/pulls/{}", pr.number),
                "--silent",
                "-f",
                &format!("title={title}"),
                "-F",
                &format!("body=@{path}"),
            ],
        )?;
    } else {
        gh(
            root,
            &[
                "pr",
                "create",
                "--repo",
                &repo,
                "--base",
                "dev",
                "--head",
                branch,
                "--title",
                title,
                "--body-file",
                path,
                "--draft",
            ],
        )?;
    }
    let pr = current(root, &repo, branch)?.ok_or("cannot find the pull request after push")?;
    if &pr.head_ref_oid != head {
        return Err("remote head changed during publication".into());
    }
    println!("{}", pr.url);
    let mut described = body;
    for file in media {
        match attach(root, &repo, &pr, file, &described) {
            Ok(body) => described = body,
            Err(error) => eprintln!(
                "ship: warning: check {} on {} and attach it manually if missing: {error}",
                file.display(),
                pr.url
            ),
        }
    }
    if draft {
        println!("ship: reviewed draft, auto-merge is off");
        return Ok(());
    }
    delivery.comment(root, &repo, pr.number)?;
    let grade = delivery.grade;
    let status = |state: &str| {
        gh(
            root,
            &[
                "api",
                "--silent",
                &format!("repos/{repo}/statuses/{head}"),
                "-f",
                "context=harness/review",
                "-f",
                &format!("state={state}"),
                "-f",
                &format!("description=Independent review: {grade}/10"),
                "-f",
                &format!("target_url={}", pr.url),
            ],
        )
    };
    // Keep the PR blocked while enabling auto-merge, even if CI already finished.
    status("pending")?;
    if pr.is_draft {
        gh(root, &["pr", "ready", &pr.url, "--repo", &repo])?;
    }
    // Ask only for auto-merge. The CLI's merge command may directly merge a clean PR.
    let mutation = "mutation($pr:ID!, $head:GitObjectID!, $title:String!, $body:String!) {
        enablePullRequestAutoMerge(input:{pullRequestId:$pr,expectedHeadOid:$head,
            mergeMethod:SQUASH,commitHeadline:$title,commitBody:$body}) { clientMutationId }
    }";
    gh(
        root,
        &[
            "api",
            "graphql",
            "-f",
            &format!("query={mutation}"),
            "-f",
            &format!("pr={}", pr.id),
            "-f",
            &format!("head={head}"),
            "-f",
            &format!("title={title} (#{})", pr.number),
            "-f",
            &format!("body=Reviewed in {}\n\n{}", pr.url, delivery.trailers),
        ],
    )?;
    status("success")?;
    println!(
        "ship: {} auto-merge is armed. Run make ship-watch for CI.",
        pr.url
    );
    Ok(())
}

// GitHub CLI may need project permissions for this edit. A failed upload must
// leave a usable description, without any local file reference.
fn attach(root: &Path, repo: &str, pr: &Pull, media: &Path, body: &str) -> Result<String> {
    let mut file = media.to_str().ok_or("invalid media path")?.to_owned();
    if !attachable_video(media) {
        let name = media.file_stem().and_then(|n| n.to_str()).unwrap_or("");
        file = format!("{file}#{}", name.replace(['-', '_'], " "));
    }
    gh(
        root,
        &["pr", "edit", &pr.url, "--repo", repo, "--attach", &file],
    )?;
    let endpoint = format!("repos/{repo}/pulls/{}", pr.number);
    let after = gh(root, &["api", &endpoint, "--jq", ".body"])?.replace("\r\n", "\n");
    let placed = describe::place_media(body, &after);
    if placed != after {
        let file = tempfile::NamedTempFile::new()?;
        fs::write(file.path(), &placed)?;
        gh(
            root,
            &[
                "api",
                "--method",
                "PATCH",
                &endpoint,
                "--silent",
                "-F",
                &format!("body=@{}", file.path().display()),
            ],
        )?;
    }
    Ok(placed)
}
