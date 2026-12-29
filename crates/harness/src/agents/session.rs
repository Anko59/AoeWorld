//! SessionStart gives Claude the checkout, the judge, the
//! rules; PreCompact saves progress that SessionStart gives back after compaction.
use crate::planning::experiment;

use super::context::{Context, RECORDS};
use std::{fs, path::Path, process::Command};

const RULES: &str = "Read AGENTS.md. Use Dockerized Make targets. Commit on a feature branch, publish with make ship and watch CI with make ship-watch. Never bypass hooks, reveal credentials or push, merge or approve protected branches.";
fn git(root: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn safe(session: &str) -> String {
    session
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(64)
        .collect()
}

fn compaction_file(root: &Path, session: &str) -> std::path::PathBuf {
    root.join(RECORDS)
        .join(format!("compact-{}.md", safe(session)))
}

pub(crate) fn start(
    context: &Context,
    runtime: super::Runtime,
    session: &str,
    source: Option<&str>,
) -> serde_json::Value {
    let root = &context.root;
    let judge = std::env::var("AOE_AGENT_HOOK_JUDGE").unwrap_or_else(|_| "unlabelled".into());
    let branch = git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    let head = git(root, &["rev-parse", "--short=12", "HEAD"]).unwrap_or_default();
    let base = git(root, &["merge-base", "HEAD", "origin/dev"]).map_or_else(
        || "origin/dev is missing: run `git fetch origin dev`".to_owned(),
        |b| format!("merge base with origin/dev {}", &b[..b.len().min(12)]),
    );
    let mut lines = vec![
        format!(
            "AoeWorld agent harness for {} (`aoe-harness agent-hook`, judge {judge}).",
            runtime.label()
        ),
        format!(
            "Checkout {} · branch {branch} · HEAD {head} · {base}.",
            root.display()
        ),
        format!("Acting role: {}.", context.role.name()),
    ];
    if crate::hooks::check(root).is_err() {
        lines.push("Git hooks are MISSING or altered: ask the person to run `make hooks-install` before any commit.".into());
    }
    if source == Some("compact")
        && let Ok(saved) = fs::read_to_string(compaction_file(root, session))
    {
        lines.push(format!("Progress saved before compaction:\n{saved}"));
    }
    lines.push(if experiment::here(root) {
        experiment::RULES.into()
    } else {
        RULES.into()
    });
    serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": "SessionStart",
            "additionalContext": lines.join("\n"),
        }
    })
}

pub(crate) fn pre_compact(context: &Context, session: &str) -> Result<(), String> {
    let root = &context.root;
    let status = git(root, &["status", "--short", "--branch"]).unwrap_or_default();
    let status: Vec<&str> = status.lines().take(200).collect();
    let log = git(root, &["log", "-8", "--oneline"]).unwrap_or_default();
    let saved = format!(
        "git status:\n{}\n\nlast commits:\n{log}\n",
        status.join("\n")
    );
    fs::create_dir_all(root.join(RECORDS)).map_err(|e| e.to_string())?;
    fs::write(compaction_file(root, session), saved).map_err(|e| e.to_string())
}
