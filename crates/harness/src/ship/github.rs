//! `make ship`'s GitHub side: `gh` checks, the pull request (found by head
//! branch, on origin's repository), the description, and the
//! showcase video probe.
use super::{Evidence, Options, Result, describe, git, levels::Levels};
pub(super) mod account;
pub(crate) use account::run as gh;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// The oldest `gh` with `pr edit --attach` (2.100) for PR videos; older ones are refused.
pub(super) const GH_MINIMUM: (u32, u32) = (2, 100);

/// A video GitHub can attach, whose file name is safe to pass to
/// `gh --attach` and to show in Markdown (no `#`, spaces, brackets or newlines).
pub(super) fn attachable_video(path: &Path) -> bool {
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
        && matches!(
            path.extension()
                .and_then(|extension| extension.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("mp4" | "mov" | "webm")
        )
}

pub(super) fn gh_version(text: &str) -> Option<(u32, u32)> {
    let version = text.split_whitespace().nth(2)?;
    let mut parts = version.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

/// What the pull request checks found before any gate ran.
#[derive(Default)]
pub(super) struct Preflight {
    /// The validated `SHIP_BODY` text.
    pub(super) body: Option<String>,
    /// The open pull request a stacked base belongs to.
    pub(super) parent: Option<super::stack::Parent>,
    /// No parent PR yet: gate/review locally and stop before publication.
    pub(super) review_ahead: bool,
    /// The base the branch's open pull request targets now, if any.
    pub(super) current_base: Option<String>,
    /// The chosen level, its floor and why.
    pub(super) level: Option<super::levels::Decision>,
}

/// Before any gate runs: a usable `gh`, a valid base, and a title and
/// description when the branch has no open pull request yet, so nothing is
/// pushed half-way.
pub(super) fn preflight_pull_request(root: &Path, options: &Options) -> Result<Preflight> {
    if let Some(video) = &options.video
        && !attachable_video(video)
    {
        return Err(format!(
            "SHIP_VIDEO {} must be a .mp4, .mov or .webm file named with letters, digits, `.`, `_` or `-` only",
            video.display()
        )
        .into());
    }
    let version = gh(root, &["--version"])?;
    match gh_version(&version) {
        Some(found) if found >= GH_MINIMUM => {}
        _ => {
            return Err(format!(
                "gh {}.{} or newer is required (found: {})",
                GH_MINIMUM.0,
                GH_MINIMUM.1,
                version.lines().next().unwrap_or_default()
            )
            .into());
        }
    }
    let situation = situation(root, &options.base)?;
    let Situation {
        parent,
        review_ahead,
        existing,
        ..
    } = &situation;
    if situation.title_required() && (options.title.is_none() || options.body_file.is_none()) {
        return Err("a new pull request needs SHIP_TITLE and SHIP_BODY (a description file); nothing was run".into());
    }
    let (template_text, level) = if let Some(body) = &options.body_file {
        let request = super::check::Request {
            body,
            title: options.title.as_deref(),
            title_required: situation.title_required(),
            video: options.video.as_deref(),
            base: &options.base,
            fetch: true,
        };
        let checked = super::check::run(root, &request)?;
        (Some(checked.text), Some(checked.decision))
    } else {
        (None, None)
    };
    Ok(Preflight {
        level,
        body: template_text,
        parent: parent.clone(),
        review_ahead: *review_ahead,
        current_base: existing.as_ref().map(|pr| pr.base.clone()),
    })
}

/// How the branch stands towards GitHub, decided once for the description
/// check and the preflight: the parent pull request of a stacked base, whether
/// the ship only reviews ahead, and the branch's own open pull request. While
/// it lives, a local unpublished parent is the selected base.
pub(super) struct Situation {
    pub(super) parent: Option<super::stack::Parent>,
    pub(super) review_ahead: bool,
    pub(super) existing: Option<OpenPr>,
    _scope: Option<crate::review::base::Scope>,
}

impl Situation {
    /// A new pull request needs a title; an open one keeps its own and a
    /// review ahead publishes nothing.
    pub(super) fn title_required(&self) -> bool {
        self.existing.is_none() && !self.review_ahead
    }
}

/// [`situation_with`] asking `gh` about the checked-out branch.
pub(super) fn situation(root: &Path, base: &str) -> Result<Situation> {
    let branch = git::branch(root)?;
    let repository = git::origin_repository(root)?;
    situation_with(
        root,
        base,
        || super::stack::parent(root, &repository, base),
        || open_pull_request(root, &repository, &branch),
    )
}

pub(super) fn situation_with(
    root: &Path,
    base: &str,
    parent: impl FnOnce() -> Result<Option<super::stack::Parent>>,
    open: impl FnOnce() -> Result<Option<OpenPr>>,
) -> Result<Situation> {
    let parent = if base == crate::review::base::DEV {
        None
    } else {
        parent()?
    };
    let review_ahead = base != crate::review::base::DEV && parent.is_none();
    let scope = if review_ahead {
        super::stack::local_commit(root, base)?;
        Some(crate::review::base::scope_local(base))
    } else {
        None
    };
    Ok(Situation {
        parent,
        review_ahead,
        existing: open()?,
        _scope: scope,
    })
}

/// A branch's open pull request: its URL and the branch it targets.
#[derive(serde::Deserialize)]
pub(super) struct OpenPr {
    pub(super) url: String,
    #[serde(rename = "baseRefName")]
    pub(super) base: String,
}

/// The open pull request whose head is `branch` (never a PR number that
/// happens to equal a numeric branch name).
pub(super) fn open_pull_request(
    root: &Path,
    repository: &str,
    branch: &str,
) -> Result<Option<OpenPr>> {
    let found = gh(
        root,
        &[
            "pr",
            "list",
            "--repo",
            repository,
            "--head",
            branch,
            "--state",
            "open",
            "--json",
            "url,baseRefName",
            "--jq",
            ".[0] // empty",
        ],
    )?;
    if found.is_empty() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_str(&found)?))
}

/// `gh pr create` into `base` (dev, or a stacked parent branch).
pub(super) fn create_args(
    repository: &str,
    base: &str,
    branch: &str,
    title: &str,
    body: &str,
) -> Vec<String> {
    [
        "pr",
        "create",
        "--repo",
        repository,
        "--base",
        base,
        "--head",
        branch,
        "--title",
        title,
        "--body-file",
        body,
    ]
    .map(str::to_owned)
    .to_vec()
}

/// Arguments of `edit_args` before its fields.
const EDIT_PREFIX: usize = 5;

/// The REST edit of a pull request (`PATCH /repos/{repo}/pulls/{n}`), moving it to `retarget`
/// when given; only the program and path when there is nothing to change. Not `gh pr edit`: it
/// reads the pull request's Project items, which needs the `read:project` scope a ship token
/// may lack ("GraphQL: Something went wrong" on every PR in the roadmap Project).
pub(super) fn edit_args(
    url: &str,
    repository: &str,
    title: Option<&str>,
    body: Option<&str>,
    retarget: Option<&str>,
) -> Vec<String> {
    let number = url.trim_end_matches('/').rsplit('/').next().unwrap_or(url);
    let mut args = vec![
        "api".to_owned(),
        "--method".to_owned(),
        "PATCH".to_owned(),
        format!("repos/{repository}/pulls/{number}"),
        "--silent".to_owned(),
    ];
    for (field, value) in [
        ("title", title.map(|t| format!("title={t}"))),
        ("body", body.map(|b| format!("body=@{b}"))),
        ("base", retarget.map(|b| format!("base={b}"))),
    ] {
        if let Some(value) = value {
            // `-F body=@file` reads the file; `-f` keeps a title or branch a literal string.
            args.push(if field == "body" { "-F" } else { "-f" }.to_owned());
            args.push(value);
        }
    }
    args
}

/// `gh pr merge --disable-auto`: take back an armed auto-merge.
pub(super) fn disable_auto_args(url: &str, repository: &str) -> Vec<String> {
    ["pr", "merge", url, "--repo", repository, "--disable-auto"]
        .map(str::to_owned)
        .to_vec()
}

/// GitHub's refusal to disable an auto-merge that was never armed.
pub(super) fn auto_merge_not_enabled(error: &str) -> bool {
    let error = error.to_ascii_lowercase();
    error.contains("auto-merge is not enabled")
        || error.contains("auto merge is not enabled")
        // GitHub's GraphQL refusal (disablePullRequestAutoMerge) for a PR with none armed.
        || error.contains("can't disable auto-merge for this pull request")
}

pub(super) fn pull_request(root: &Path, evidence: &Evidence, options: &Options) -> Result<String> {
    let branch = evidence.branch.as_str();
    let repository = git::origin_repository(root)?;
    let existing = open_pull_request(root, &repository, branch)?;
    upsert(root, evidence, options, existing, false)
}

/// Upsert a PR using the lookup made before the draft push, or the normal final lookup.
pub(super) fn upsert(
    root: &Path,
    evidence: &Evidence,
    options: &Options,
    existing: Option<OpenPr>,
    draft: bool,
) -> Result<String> {
    let branch = evidence.branch.as_str();
    let repository = git::origin_repository(root)?;
    let body = options.body_file.as_ref().map(|p| p.display().to_string());
    let title = options
        .title
        .as_deref()
        .map(crate::planning::ship_issue::references);
    let url = match existing {
        Some(pr) => {
            let retarget = super::stack::retarget(Some(&pr.base), &options.base);
            // Auto-merge armed by an earlier ship into dev must not merge
            // this branch into a stacked parent.
            if retarget.is_some_and(|base| base != crate::review::base::DEV) {
                let args = disable_auto_args(&pr.url, &repository);
                match gh(root, &args.iter().map(String::as_str).collect::<Vec<_>>()) {
                    Err(error) if !auto_merge_not_enabled(&error.to_string()) => return Err(error),
                    _ => {}
                }
            }
            let args = edit_args(
                &pr.url,
                &repository,
                title.as_deref(),
                body.as_deref(),
                retarget,
            );
            if args.len() > EDIT_PREFIX {
                gh(root, &args.iter().map(String::as_str).collect::<Vec<_>>())?;
            }
            pr.url
        }
        None => {
            let (Some(title), Some(body)) = (title.as_deref(), body.as_deref()) else {
                return Err(
                    "a new pull request needs SHIP_TITLE and SHIP_BODY (a description file)".into(),
                );
            };
            let mut args = create_args(&repository, &options.base, branch, title, body);
            if draft {
                args.push("--draft".into());
            }
            gh(root, &args.iter().map(String::as_str).collect::<Vec<_>>())?
        }
    };
    println!("{url}");
    Ok(url)
}

/// Run one publication call. GitHub refuses to arm auto-merge on a pull
/// request that is already mergeable ("clean status"); that merge call is then
/// made directly, still pinned to the reviewed commit by --match-head-commit.
pub(crate) fn publish_call(root: &Path, call: &[String]) -> Result<()> {
    let args: Vec<&str> = call.iter().map(String::as_str).collect();
    match gh(root, &args) {
        Ok(_) => Ok(()),
        Err(error) => match direct_merge(call, &error.to_string()) {
            Some(direct) => {
                let direct: Vec<&str> = direct.iter().map(String::as_str).collect();
                gh(root, &direct).map(|_| ())
            }
            None => Err(error),
        },
    }
}

/// The same merge without `--auto`, when GitHub refused auto-merge because the
/// pull request is already clean and the call is pinned to a commit.
pub(crate) fn direct_merge(call: &[String], error: &str) -> Option<Vec<String>> {
    let merge = call.first().map(String::as_str) == Some("pr")
        && call.get(1).map(String::as_str) == Some("merge")
        && call.iter().any(|a| a == "--auto")
        && call.iter().any(|a| a == "--match-head-commit");
    (merge && error.contains("clean status"))
        .then(|| call.iter().filter(|a| *a != "--auto").cloned().collect())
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

/// Attaches the showcase video to the pull request at `url` and puts it in the `What` section of
/// its description (`SHIP_VIDEO`); nothing to do without a video.
pub(super) fn attach_video(root: &Path, url: &str, options: &Options) -> Result<()> {
    let (Some(video), Some(body)) = (&options.video, &options.body_file) else {
        return Ok(());
    };
    let repository = git::origin_repository(root)?;
    let body = body.display().to_string();
    let video = video.display().to_string();
    // `gh pr edit` is the only upload path and reads the PR's Project items: when it fails, the
    // ship goes on without the video rather than leaving the PR a draft. The body was already
    // written over REST, so the upload only appends the asset.
    if let Err(error) = gh(
        root,
        &["pr", "edit", url, "--repo", &repository, "--attach", &video],
    ) {
        eprintln!(
            "ship: the video upload failed ({error}); the pull request goes on without it: \
             attach {video} by hand"
        );
        return Ok(());
    }
    let remote_body = gh(
        root,
        &[
            "pr",
            "view",
            url,
            "--repo",
            &repository,
            "--json",
            "body",
            "--jq",
            ".body",
        ],
    )?;
    let submitted_body = fs::read_to_string(&body)?;
    let body_with_video = describe::place_video_in_what(&submitted_body, &remote_body);
    fs::write(&body, body_with_video)?;
    let args = edit_args(url, &repository, None, Some(&body), None);
    gh(root, &args.iter().map(String::as_str).collect::<Vec<_>>())?;
    Ok(())
}

/// The two-part description: the agent's template and the review.
pub(super) fn description(
    root: &Path,
    evidence: &Evidence,
    options: &Options,
    report: &crate::review::Report,
    body: &str,
) -> Result<PathBuf> {
    let levels = Levels::load(root)?;
    let mut template = describe::Template::parse(body, &levels)?;
    template.for_ai += &crate::planning::duel::notes_text(&options.notes);
    let video = options
        .video
        .as_ref()
        .and_then(|v| v.file_name())
        .map(|n| n.to_string_lossy().into_owned());
    let metrics = super::metrics::table(
        root,
        &evidence.base_branch,
        levels.spec(template.level).metrics,
    )?;
    let distribution = super::levels::stats::summary_line(root, &levels);
    let text = describe::render(
        &template,
        video.as_deref(),
        report,
        evidence,
        &describe::Extras {
            footer: &describe::footer(options.runtime),
            metrics: &metrics,
            distribution: &distribution,
        },
    );
    let text = match &options.parent {
        Some(parent) => format!("{}\n{text}", super::stack::note(parent)),
        None => text,
    };
    // A private directory in the git common dir, never a guessable /tmp path.
    let path = super::evidence::directory(root)?
        .with_file_name("bodies")
        .join(format!("{}.md", report.head));
    fs::create_dir_all(path.parent().ok_or("no body directory")?)?;
    fs::write(&path, crate::planning::ship_issue::references(&text))?;
    Ok(path)
}
