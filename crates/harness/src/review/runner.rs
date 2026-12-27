//! Launch reviewers headless on a runtime, with the tier's model and effort,
//! `AOE_AGENT_ROLE=reviewer` (the hooks keep them read-only) and read-only
//! tools where the runtime allows a tool list. Reviewers of one round run in
//! parallel; each answer is the JSON between the AOE-REVIEW markers.
use super::{config::Model, protocol};
use crate::{
    agents::{Runtime, launch},
    process::{Cancellation, CaptureExit, capture_command},
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::Duration,
};

/// A session that ran to the end but printed no answer between the markers.
pub(crate) const NO_ANSWER: &str = "no AOE-REVIEW answer";

/// One reviewer session's budget.
const BUDGET: Duration = Duration::from_secs(1800);

/// Three total attempts; tests inject the wait without sleeping.
const RATE_LIMIT_BACKOFF: [Duration; 2] = [Duration::from_secs(60), Duration::from_secs(180)];
pub(crate) const RATE_LIMIT_ADVICE: &str = "wait and ship again; nothing needs changing";

/// Numbers each session's private dsh patch file within this process.
static SESSION: AtomicU64 = AtomicU64::new(0);

/// The reviewer command, and the session's own patch file to remove after
/// it (dsh only: parallel sessions never share one).
pub(crate) fn command(
    runtime: Runtime,
    root: &Path,
    model: &Model,
    prompt: &str,
) -> Result<(Command, Option<PathBuf>), String> {
    let mut scratch = None;
    let mut command = match runtime {
        Runtime::Claude => {
            let mut c = Command::new("claude");
            c.args(["-p", "--output-format", "json", "--max-turns", "60"]);
            c.args([
                "--allowedTools=Read,Grep,Glob,Bash",
                "--model",
                &model.model,
                "--effort",
                &model.effort,
            ]);
            c
        }
        Runtime::Codex => {
            let mut c = Command::new("codex");
            c.args([
                "exec",
                "--json",
                "--dangerously-bypass-hook-trust",
                "-s",
                "read-only",
            ]);
            // In-process sub-agents multiply contexts and poll each other (`wait_agent`),
            // re-reading every context on each poll; harness agents are single sessions.
            c.args(["--disable", "multi_agent"]);
            c.args([
                "-m",
                &model.model,
                "-c",
                &format!("model_reasoning_effort=\"{}\"", model.effort),
            ]);
            c.arg("-c").arg(format!(
                "projects.{}.trust_level=\"trusted\"",
                json_string(&root.display().to_string())
            ));
            for setting in launch::codex_hooks(root)? {
                c.arg("-c").arg(setting);
            }
            c
        }
        Runtime::Dsh => {
            let (provider, name) = model
                .model
                .split_once('/')
                .ok_or("dsh models are `provider/model`")?;
            let records = root.join(".cache/agent-hook");
            fs::create_dir_all(&records).map_err(|e| e.to_string())?;
            let patch = records.join(format!(
                "dsh-review-{}-{}.patch.yml",
                std::process::id(),
                SESSION.fetch_add(1, Ordering::Relaxed)
            ));
            let body = format!(
                "{}- id: agent-default-model\n  config:\n    provider: {}\n    model: {}\n    reasoningEffort: {}\n",
                launch::dsh_hooks(root),
                json_string(provider),
                json_string(name),
                json_string(&model.effort)
            );
            fs::write(&patch, body).map_err(|e| e.to_string())?;
            scratch = Some(patch.clone());
            let mut c = Command::new("npx");
            c.args([
                "--yes",
                launch::DSH_PACKAGE,
                "--profile",
                "headless",
                "--patch",
            ]);
            c.arg(patch).arg("--json");
            c
        }
        Runtime::Pi => {
            let mut c = Command::new("pi");
            c.args([
                "-p",
                "--mode",
                "json",
                "--no-session",
                "-a",
                "--tools",
                "read,grep,find,ls,bash",
            ]);
            c.arg("--model")
                .arg(format!("{}:{}", model.model, model.effort));
            c
        }
    };
    command
        .arg(prompt)
        .current_dir(root)
        .env("AOE_AGENT_ROLE", "reviewer");
    Ok((command, scratch))
}

fn json_string(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into())
}

/// Run one session, retrying transient capacity failures, then try the other
/// supported runtime once. The fallback model is selected by the caller.
pub(crate) fn ask(
    runtime: Runtime,
    root: &Path,
    model: &Model,
    fallback: Option<(Runtime, &Model)>,
    prompt: &str,
) -> (Result<String, String>, bool) {
    ask_fallback_with(
        runtime,
        |which| {
            let selected = if which == runtime {
                model
            } else {
                fallback.ok_or("fallback model is missing")?.1
            };
            command(which, root, selected, prompt)
        },
        wait_for_retry,
    )
}

pub(super) fn ask_fallback_with(
    runtime: Runtime,
    mut launch: impl FnMut(Runtime) -> Result<(Command, Option<PathBuf>), String>,
    wait: impl FnMut(Duration),
) -> (Result<String, String>, bool) {
    let result = ask_with(|| launch(runtime), wait);
    let other = match runtime {
        Runtime::Codex => Some(Runtime::Claude),
        Runtime::Claude => Some(Runtime::Codex),
        _ => None,
    };
    if result
        .as_ref()
        .is_err_and(|error| error.starts_with("reviewer rate-limited after "))
        && let Some(other) = other
    {
        eprintln!(
            "reviewer rate-limited; trying {} runtime",
            super::config::runtime_key(other)
        );
        let alternate = run_once(|| launch(other)).0;
        return (
            alternate.map_err(|error| format!("{}; fallback failed: {error}", result.unwrap_err())),
            true,
        );
    }
    (result, false)
}

/// Killing the client process group does not end a Docker build. Never
/// select by worktree: several reviewers can be there at the same time.
pub(super) fn clean_up(
    id: &str,
    mut docker: impl FnMut(&[&str]) -> Result<String, Box<dyn std::error::Error>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let filter = format!("label=aoe.reviewer={id}");
    let listing = docker(&["ps", "-aq", "--no-trunc", "--filter", &filter])?;
    let mut args = vec!["rm", "-f"];
    for container in listing.lines() {
        if container.len() != 64 || !container.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("invalid Docker container id".into());
        }
        args.push(container);
    }
    if args.len() > 2 {
        docker(&args)?;
    }
    Ok(())
}

fn run_once(
    launch: impl FnOnce() -> Result<(Command, Option<PathBuf>), String>,
) -> (Result<String, String>, bool) {
    let (mut command, scratch) = match launch() {
        Ok(command) => command,
        Err(error) => return (Err(error), false),
    };
    let id = format!(
        "{}-{}-{}",
        std::process::id(),
        super::now(),
        SESSION.fetch_add(1, Ordering::Relaxed)
    );
    let reviewer = command.get_envs().any(|(key, _)| key == "AOE_AGENT_ROLE");
    command.env("AOE_REVIEW_RUN", &id);
    let captured = capture_command(command, BUDGET, &Cancellation::default());
    if reviewer && let Err(error) = clean_up(&id, crate::process::suspend::containers::docker) {
        eprintln!("review: cannot clean up containers for {id}: {error}");
    }
    if let Some(patch) = scratch {
        let _ = fs::remove_file(patch);
    }
    let stdout = String::from_utf8_lossy(&captured.stdout);
    let stderr = String::from_utf8_lossy(&captured.stderr);
    let limited = matches!(captured.exit, CaptureExit::Failed(_) | CaptureExit::Success)
        && (rate_limited(&stdout) || rate_limited(&stderr));
    (answer(&stdout, &stderr, &captured.exit), limited)
}

/// Three attempts; tests inject the wait without sleeping.
pub(super) fn ask_with(
    mut launch: impl FnMut() -> Result<(Command, Option<PathBuf>), String>,
    mut wait: impl FnMut(Duration),
) -> Result<String, String> {
    for attempt in 0..=RATE_LIMIT_BACKOFF.len() {
        let (result, limited) = run_once(&mut launch);
        if result.is_ok() || !limited {
            return result;
        }
        if let Some(delay) = RATE_LIMIT_BACKOFF.get(attempt) {
            eprintln!("reviewer rate-limited; retrying in {}s", delay.as_secs());
            wait(*delay);
        } else {
            return Err(format!(
                "reviewer rate-limited after {} attempts: {}; {RATE_LIMIT_ADVICE}",
                attempt + 1,
                result.unwrap_err()
            ));
        }
    }
    unreachable!("the last attempt returns")
}

fn wait_for_retry(delay: Duration) {
    #[cfg(test)]
    if std::env::var_os("AOE_REVIEW_LIVE_TEST_CHILD").is_some() {
        return;
    }
    thread::sleep(delay);
}

/// Recognize specific diagnostics, never an unrelated bare 429.
fn rate_limited(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let words: Vec<_> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let status_429 = ["http 429", "status 429"].iter().any(|phrase| {
        lower.match_indices(*phrase).any(|(index, _)| {
            let before = index.checked_sub(1).and_then(|i| lower.as_bytes().get(i));
            let after = lower.as_bytes().get(index + phrase.len());
            before.is_none_or(|c| !c.is_ascii_alphanumeric())
                && after.is_none_or(|c| !c.is_ascii_alphanumeric())
        })
    });
    status_429
        || words.windows(3).any(|w| w == ["too", "many", "requests"])
        || words.windows(2).any(|w| {
            matches!(
                w,
                ["rate", "limit" | "limited"] | ["usage", "limit"] | ["at", "capacity"]
            )
        })
}

/// The answer of a session: read from stdout only (where every runtime prints
/// its result; stderr may echo the prompt) and only after a clean exit.
pub(crate) fn answer(stdout: &str, stderr: &str, exit: &CaptureExit) -> Result<String, String> {
    let tail = |text: &str| -> String {
        let chars: Vec<char> = text.chars().collect();
        chars[chars.len().saturating_sub(400)..].iter().collect()
    };
    match (exit, protocol::extract(stdout)) {
        (CaptureExit::Success, Some(answer)) => Ok(answer),
        (CaptureExit::Deadline, _) => Err(format!("reviewer exceeded {}s", BUDGET.as_secs())),
        (CaptureExit::Success, None) => Err(format!("{NO_ANSWER}: {}", tail(stdout))),
        (exit, _) => Err(format!(
            "reviewer session failed ({exit:?}): {}",
            tail(&format!("{stdout}{stderr}"))
        )),
    }
}

/// Ask every prompt in parallel; answers come back in prompt order.
pub(crate) fn ask_all(
    runtime: Runtime,
    root: &Path,
    model: &Model,
    fallback: Option<(Runtime, &Model)>,
    prompts: Vec<String>,
    used: &std::sync::atomic::AtomicBool,
) -> Vec<Result<String, String>> {
    thread::scope(|scope| {
        let handles: Vec<_> = prompts
            .iter()
            .map(|prompt| {
                scope.spawn(move || {
                    let (answer, switched) = ask(runtime, root, model, fallback, prompt);
                    if switched {
                        used.store(true, Ordering::Relaxed);
                    }
                    answer
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| Err("reviewer thread panicked".into()))
            })
            .collect()
    })
}
