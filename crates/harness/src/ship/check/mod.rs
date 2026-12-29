//! The whole description check (docs/shipping.md): every problem of the
//! body, video and title in one list, found before anything slow runs.
//! `make ship` runs it ahead of the lock wait, the gates and the review;
//! `make describe-check` runs it alone.
#[cfg(test)]
mod tests;

use super::{Options, git, github};
use std::{
    fmt, fs,
    path::{Path, PathBuf},
};

/// What to check: the description file and the optional title and video.
pub(super) struct Request<'a> {
    pub(super) body: &'a Path,
    pub(super) title: Option<&'a str>,
    /// A new pull request needs a title; an open one keeps its own.
    pub(super) title_required: bool,
    pub(super) video: Option<&'a Path>,
}

/// Every problem found, one line each.
#[derive(Debug)]
pub(super) struct Problems(pub(super) Vec<String>);

impl fmt::Display for Problems {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "description: {} problem{}; fix them all, then run again (`make describe-check` checks without shipping):",
            self.0.len(),
            if self.0.len() == 1 { "" } else { "s" }
        )?;
        for (index, problem) in self.0.iter().enumerate() {
            write!(out, "\n  {}. {problem}", index + 1)?;
        }
        Ok(())
    }
}

impl std::error::Error for Problems {}

/// `make ship`: every description problem first (before the lock wait, the
/// gates and the review), then the lock, then the ship.
pub(super) fn publish(root: &Path, options: &Options) -> super::Result<()> {
    if let Some(body) = &options.body_file {
        super::stack::refuse_base(&options.base, &git::branch(root)?)?;
        let situation = github::situation(root, &options.base).ok();
        early(root, options, body, situation.as_ref())?;
    }
    let options = Options {
        lock: super::lock::Handoff::holding(super::lock::acquire(root, "make ship")?),
        ..options.clone()
    };
    super::ship(root, &options).map(|_| ())
}

/// The check `make ship` runs up front, with the base, parent and scope of
/// the ship itself (`situation` and its scope live until it returns). A failed `gh` lookup
/// leaves the title and a local parent to the preflight, which stops on it.
pub(super) fn early(
    root: &Path,
    options: &Options,
    body: &Path,
    situation: Option<&github::Situation>,
) -> Result<String, Problems> {
    run(
        root,
        &Request {
            body,
            title: options.title.as_deref(),
            title_required: situation.is_some_and(github::Situation::title_required),
            video: options.video.as_deref(),
        },
    )
}

/// `make describe-check`: the description check alone; read-only, no lock.
pub(super) fn command(root: &Path) -> super::Result<()> {
    let env = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let body = env("SHIP_BODY").map(PathBuf::from).ok_or(
        "SHIP_BODY is required: `make describe-check SHIP_BODY=<file> [SHIP_TITLE=…] [SHIP_VIDEO=<file>]`",
    )?;
    let options = Options {
        title: env("SHIP_TITLE"),
        video: env("SHIP_VIDEO").map(PathBuf::from),
        base: env("SHIP_BASE").unwrap_or_else(|| "dev".into()),
        ..Options::default()
    };
    super::stack::refuse_base(&options.base, &git::branch(root)?)?;
    let situation = github::situation(root, &options.base);
    early(root, &options, &body, situation.as_ref().ok())?;
    println!("description: OK");
    if situation.is_err() && options.title.is_none() {
        println!("title: not checked (gh unavailable)");
    }
    Ok(())
}

pub(super) fn run(root: &Path, request: &Request) -> Result<String, Problems> {
    let text = match fs::read_to_string(request.body) {
        Ok(text) => text,
        Err(error) => {
            return Err(Problems(vec![format!(
                "SHIP_BODY {} cannot be read ({error}); point it at the description file",
                request.body.display()
            )]));
        }
    };
    let mut problems = Vec::new();
    if text.trim().is_empty() {
        problems.push("SHIP_BODY is empty".into());
    }
    if let Some(video) = request.video
        && let Err(error) = github::probe_video(root, video)
    {
        problems.push(error.to_string());
    }
    match request.title {
        None if request.title_required => {
            problems.push("a new pull request needs SHIP_TITLE: pass a short title".to_owned())
        }
        Some(title) if title.trim().is_empty() => {
            problems.push("SHIP_TITLE is empty: pass a short title".to_owned());
        }
        _ => {}
    }
    if problems.is_empty() {
        Ok(text)
    } else {
        Err(Problems(problems))
    }
}
