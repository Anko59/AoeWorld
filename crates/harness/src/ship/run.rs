//! Run registry gates as written (`sh -c <command>` from the checkout root)
//! with their budgets. Shared by the agent stop rule and `ship`.
use crate::{
    gates::registry::{Capability, Gate},
    jobs::{JobEnv, guard::Guard},
    process::{Cancellation, CaptureExit, capture_command, load},
};
use serde::{Deserialize, Serialize};
use std::{path::Path, process::Command, time::Duration};

const TAIL_LINES: usize = 40;

/// What the resource launcher prints when it refuses a build container (exit 75).
pub(crate) const POOL_BUSY: &str = "build pool busy:";

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum GateVerdict {
    Pass,
    Fail,
    /// The gate needs Docker and Docker is not reachable: nothing was proven.
    Unavailable,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct GateResult {
    pub(crate) gate: String,
    pub(crate) verdict: GateVerdict,
    pub(crate) seconds: f32,
    /// Last non-empty output line (at most 120 characters).
    pub(crate) summary: String,
    /// The last 40 lines of output when the gate did not pass.
    pub(crate) tail: String,
    /// Every attempt when a suspend interrupted this gate.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) attempts: Vec<Attempt>,
}

/// One run of a gate that needed a suspend retry.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Attempt {
    pub(crate) seconds: f32,
    pub(crate) verdict: GateVerdict,
    /// Whether this run hit its budget.
    pub(crate) timed_out: bool,
    /// The machine load at the deadline (empty when it did not time out, or could not be read).
    pub(crate) load: String,
}

impl Attempt {
    fn describe(&self) -> String {
        let outcome = match (self.timed_out, self.verdict) {
            (true, _) => "timed out",
            (false, GateVerdict::Pass) => "passed",
            (false, _) => "failed",
        };
        if self.load.is_empty() {
            format!("{outcome} after {:.1}s", self.seconds)
        } else {
            format!("{outcome} after {:.1}s; {}", self.seconds, self.load)
        }
    }
}

/// Deadline load observations; overloaded timeouts never retry. A gate the build pool
/// refused waits a bounded time and is then unavailable, never red: it proved nothing.
pub(crate) struct Retry {
    load: Box<load::Reader<'static>>,
    /// The first pause before rerunning a gate the build pool refused; it doubles.
    busy_pause: Duration,
    /// The most a gate waits for the build pool before it is reported unavailable.
    busy_budget: Duration,
}
impl Retry {
    pub(crate) fn here() -> Self {
        Self {
            load: Box::new(load::read),
            busy_pause: Duration::from_secs(15),
            busy_budget: Duration::from_secs(180),
        }
    }
    pub(crate) fn never() -> Self {
        Self::here()
    }
}

/// Whether `get` reports CI (`GITHUB_ACTIONS` or `CI` set to a non-empty value).
pub(crate) fn in_ci(get: impl Fn(&str) -> Option<String>) -> bool {
    ["GITHUB_ACTIONS", "CI"]
        .iter()
        .any(|name| get(name).is_some_and(|value| !value.is_empty()))
}

impl GateResult {
    pub(crate) fn line(&self) -> String {
        let label = match self.verdict {
            GateVerdict::Pass => "PASS",
            GateVerdict::Fail => "FAIL",
            GateVerdict::Unavailable => "UNAVAILABLE",
        };
        let attempts: String = self
            .attempts
            .iter()
            .enumerate()
            .map(|(index, attempt)| format!("\n    attempt {}: {}", index + 1, attempt.describe()))
            .collect();
        format!(
            "  {label} {} {:.1}s {}{attempts}",
            self.gate, self.seconds, self.summary
        )
    }
}

type TakeJob = fn(&Path, &str, &JobEnv) -> crate::jobs::Result<crate::jobs::guard::Guard>;

pub(crate) fn run_gates(root: &Path, gates: &[&Gate], slots: &JobEnv) -> Vec<GateResult> {
    run_gates_with(root, gates, slots, crate::jobs::guard::hold_timed)
}

/// Gates for the bounded agent stop hook; a timeout fails immediately.
pub(crate) fn run_gates_once(root: &Path, gates: &[&Gate], slots: &JobEnv) -> Vec<GateResult> {
    run_gates_scoped(
        root,
        gates,
        slots,
        crate::jobs::hold,
        None,
        &Retry::never(),
        false,
    )
}

/// `run_gates` for a local preflight: `test-unit` tests only the crates the
/// changes since `merge_base` affect (never in CI or with `AOE_TEST_ALL=1`).
pub(crate) fn run_gates_selecting(
    root: &Path,
    gates: &[&Gate],
    slots: &JobEnv,
    merge_base: &str,
) -> Vec<GateResult> {
    let select =
        crate::native::affected::allowed(crate::native::affected::real_env).then_some(merge_base);
    run_gates_scoped(
        root,
        gates,
        slots,
        crate::jobs::guard::hold_timed,
        select,
        &Retry::here(),
        true,
    )
}

/// `run_gates` with the retry policy injected for fixtures.
pub(crate) fn run_gates_retrying(
    root: &Path,
    gates: &[&Gate],
    slots: &JobEnv,
    take: TakeJob,
    retry: &Retry,
) -> Vec<GateResult> {
    run_gates_scoped(root, gates, slots, take, None, retry, true)
}

/// The same gate path with admission injected for failure fixtures.
pub(crate) fn run_gates_with(
    root: &Path,
    gates: &[&Gate],
    slots: &JobEnv,
    take: TakeJob,
) -> Vec<GateResult> {
    run_gates_retrying(root, gates, slots, take, &Retry::here())
}

fn run_gates_scoped(
    root: &Path,
    gates: &[&Gate],
    slots: &JobEnv,
    take: TakeJob,
    select: Option<&str>,
    retry: &Retry,
    observe: bool,
) -> Vec<GateResult> {
    let mut docker: Option<bool> = None;
    let mut results = Vec::new();
    for gate in gates {
        if gate.capabilities.contains(&Capability::Docker)
            && !*docker.get_or_insert_with(docker_available)
        {
            results.push(GateResult {
                gate: gate.id.clone(),
                verdict: GateVerdict::Unavailable,
                seconds: 0.0,
                summary: "Docker is not reachable".into(),
                tail: String::new(),
                attempts: Vec::new(),
            });
            continue;
        }
        let job = match take(root, &gate.id, slots) {
            Ok(job) => job,
            Err(error) => {
                results.push(GateResult {
                    gate: gate.id.clone(),
                    verdict: GateVerdict::Unavailable,
                    seconds: 0.0,
                    summary: error.to_string(),
                    tail: String::new(),
                    attempts: Vec::new(),
                });
                break;
            }
        };
        results.push(run_one(root, gate, &job, select, retry, observe));
    }
    results
}

fn run_one(
    root: &Path,
    gate: &Gate,
    job: &Guard,
    select: Option<&str>,
    retry: &Retry,
    observe: bool,
) -> GateResult {
    let mut suspend_retried = false;
    let mut attempts = Vec::new();
    let (mut pause, mut waited) = (retry.busy_pause, Duration::ZERO);
    loop {
        let run = run_once(root, gate, job, select, &retry.load, observe);
        attempts.push(run.attempt);
        let mut result = run.result;
        if result.verdict == GateVerdict::Fail && result.tail.contains(POOL_BUSY) {
            if waited < retry.busy_budget {
                eprintln!(
                    "{}: the build pool is busy; rerunning in {} s",
                    gate.id,
                    pause.as_secs()
                );
                std::thread::sleep(pause);
                waited += pause;
                pause = (pause * 2).min(retry.busy_budget);
                continue;
            }
            result.verdict = GateVerdict::Unavailable;
            result.summary = format!(
                "the build pool stayed busy for {} s; nothing was checked: {}",
                waited.as_secs(),
                result.summary
            );
        }
        if let Some(at) = run.suspended.filter(|_| !suspend_retried) {
            if let Err(error) = crate::process::suspend::containers::stop_interrupted() {
                result.verdict = GateVerdict::Unavailable;
                result.summary = format!(
                    "interrupted by a host suspend at {at}; could not stop interrupted containers: {error}"
                );
                result.attempts = attempts;
                return result;
            }
            eprintln!(
                "{}: interrupted by a host suspend at {at}; retrying once",
                gate.id
            );
            suspend_retried = true;
            continue;
        }
        if attempts.len() > 1 {
            result.attempts = attempts;
        }
        return result;
    }
}

/// One run of a gate's command under its budget.
struct Run {
    result: GateResult,
    attempt: Attempt,
    /// The wall time a host suspend interrupted this run.
    suspended: Option<String>,
}

fn run_once(
    root: &Path,
    gate: &Gate,
    slot: &Guard,
    select: Option<&str>,
    reader: &load::Reader<'_>,
    observe: bool,
) -> Run {
    let run = |script: &str, seconds: u32| {
        let mut command = Command::new("sh");
        command
            .args(["-c", script])
            .current_dir(root)
            .envs(slot.env());
        if let (Some(base), "test-unit") = (select, gate.id.as_str()) {
            command.env("AOE_TEST_SELECT", base);
        }
        capture_command(
            command,
            Duration::from_secs(seconds.into()),
            &Cancellation::default(),
        )
    };
    // A cold judge can take longer than the entire report budget. A failed
    // preparation is a failed attempt, subject to the same admission retries.
    const BUILD: u32 = 600;
    let failure = (gate.id == "check-fixtures-report")
        .then(|| run("make fixtures-loader", BUILD))
        .filter(|result| !matches!(result.exit, CaptureExit::Success));
    let preparing = failure.is_some();
    let stage = format!("gate/{}", gate.id);
    if observe {
        crate::timeline::mark(root, &stage, "start", serde_json::json!({}));
    }
    let captured = failure.unwrap_or_else(|| run(&gate.command, gate.budget_s));
    if observe {
        crate::timeline::mark(
            root,
            &stage,
            "end",
            serde_json::json!({
                "ok":matches!(captured.exit, CaptureExit::Success), "timed_out":matches!(captured.exit, CaptureExit::Deadline)
            }),
        );
    }
    let mut output = String::from_utf8_lossy(&captured.stdout).into_owned();
    output.push_str(&String::from_utf8_lossy(&captured.stderr));
    let output = strip_ansi(&output);
    let last = output
        .lines()
        .rev()
        // The resource observer reports after every container: never the summary.
        .find(|l| !l.trim().is_empty() && !l.trim_start().starts_with("resource: "))
        .unwrap_or_default()
        .trim();
    let passed = matches!(captured.exit, CaptureExit::Success);
    let timed_out = matches!(captured.exit, CaptureExit::Deadline);
    let suspended = match &captured.exit {
        CaptureExit::Suspended { at } => Some(at.clone()),
        _ => None,
    };
    let load = if timed_out { reader() } else { None };
    let mut summary: String = last.chars().take(120).collect();
    if let Some(at) = &suspended {
        summary = format!("interrupted by a host suspend at {at}; {summary}");
    }
    if timed_out {
        summary = over_budget(
            if preparing { BUILD } else { gate.budget_s },
            &summary,
            &|| load,
        );
    }
    if preparing {
        summary = format!("preparing fixture loader: {summary}");
    }
    let tail = if passed {
        String::new()
    } else {
        let lines: Vec<&str> = output.lines().collect();
        lines[lines.len().saturating_sub(TAIL_LINES)..].join("\n")
    };
    let verdict = if passed {
        GateVerdict::Pass
    } else {
        GateVerdict::Fail
    };
    let seconds = captured.duration.as_secs_f32();
    Run {
        result: GateResult {
            gate: gate.id.clone(),
            verdict,
            seconds,
            summary,
            tail,
            attempts: Vec::new(),
        },
        attempt: Attempt {
            seconds,
            verdict,
            timed_out,
            load: load.as_ref().map(load::Load::note).unwrap_or_default(),
        },
        suspended,
    }
}

/// The summary of a gate that hit its budget, with the machine load then.
pub(super) fn over_budget(budget_s: u32, last: &str, reader: &load::Reader<'_>) -> String {
    let load = load::note(reader);
    let load = if load.is_empty() {
        load
    } else {
        format!(" ({load})")
    };
    format!("over its {budget_s}s budget{load}; {last}")
}

fn docker_available() -> bool {
    let mut command = Command::new("docker");
    command.arg("info");
    matches!(
        capture_command(command, Duration::from_secs(10), &Cancellation::default()).exit,
        CaptureExit::Success
    )
}

pub(crate) fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests;
