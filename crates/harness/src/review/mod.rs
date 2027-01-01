//! One decision on the exact diff that will be pushed: a reviewer reads each changed line once, a
//! second session checks what would block, and later reviews check the fixes (docs/shipping.md).
use crate::process::{Cancellation, CaptureExit, capture_command};
use crate::ship::git::{Subject, git_raw};
use memory::{Memory, Plan};
use std::{path::Path, process::Command, time::Duration};
mod memory;

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub(crate) struct Report {
    pub grade: u8,
    pub summary: String,
    pub findings: Vec<Finding>,
    #[serde(default, skip_serializing)]
    rulings: Vec<Ruling>,
    /// No session ran for it: an earlier run reviewed the same diff.
    #[serde(skip)]
    pub reused: bool,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub(crate) struct Finding {
    pub severity: String,
    pub detail: String,
    pub test_integrity: bool,
}

/// What a session says of one numbered finding it was asked about.
#[derive(Clone, Debug, serde::Deserialize)]
struct Ruling {
    id: usize,
    stands: bool,
    evidence: String,
}

impl Finding {
    fn serious(&self) -> bool {
        self.severity != "minor"
    }
}

impl Report {
    fn parse(answer: &str) -> Result<Self, String> {
        let text = answer
            .trim()
            .trim_start_matches("```json")
            .trim_matches('`');
        let mut report: Self =
            serde_json::from_str(text).map_err(|e| format!("review response: {e}: {answer}"))?;
        if report.grade > 10
            || report.summary.trim().is_empty()
            || report.findings.iter().any(|f| {
                f.detail.trim().is_empty()
                    || !matches!(f.severity.as_str(), "critical" | "major" | "minor")
            })
        {
            return Err(format!("invalid review: {answer}"));
        }
        let safe = |s: &str| {
            crate::planning::ship_issue::references(
                &s.split_whitespace().collect::<Vec<_>>().join(" "),
            )
        };
        report.summary = safe(&report.summary);
        for f in &mut report.findings {
            f.detail = safe(&f.detail);
        }
        for r in &mut report.rulings {
            r.evidence = safe(&r.evidence);
        }
        Ok(report)
    }
    /// Every finding the session was asked about has exactly one ruling.
    fn ruling_on(self, count: usize) -> Result<Self, String> {
        let mut ids: Vec<_> = self.rulings.iter().map(|r| r.id).collect();
        ids.sort_unstable();
        if ids.into_iter().eq(1..=count) {
            Ok(self)
        } else {
            Err(format!("the review did not rule on its {count} findings"))
        }
    }
    pub fn passed(&self) -> bool {
        self.grade >= 7 && !self.findings.iter().any(Finding::serious)
    }
    pub fn headline(&self) -> String {
        format!("**Independent review: {}/10**", self.grade)
    }
    pub fn markdown(&self) -> String {
        let mut s = format!("{}\n\n{}", self.headline(), self.summary);
        for f in &self.findings {
            s.push_str(&format!("\n\n- **{}** {}", f.severity, f.detail));
        }
        s
    }
}

const RULES: &str = include_str!("rules.md");
const ANSWER: &str = r#"Return only JSON, with an integer grade from 0 to 10, below 7 for any critical or major finding. Say in the summary what you checked and what risk remains. Severity is critical, major or minor. Set test_integrity for a weakened test. Example: {"grade":8,"summary":"...","findings":[{"severity":"minor","detail":"path:line and trigger","test_integrity":false}],"rulings":[]}"#;
const RULE: &str = r#"Put one ruling for every numbered finding in "rulings": {"id":1,"stands":true,"evidence":"path:line and why"}."#;

/// Reviews the branch, or only what is new since its last review, and remembers the result.
pub(crate) fn review(
    root: &Path,
    base: &str,
    subject: &Subject,
    title: &str,
    body: &str,
) -> Result<Report, String> {
    let head = subject.head.as_str();
    let diff = git_raw(root, &["diff", "--binary", base, head])?;
    let patch = blake3::hash(diff.as_bytes()).to_hex().to_string();
    let previous = Memory::load(root, &subject.branch)?;
    let (scope, open) = match memory::plan(previous.as_ref(), &patch)? {
        Plan::Reuse => {
            eprintln!("review: this change has passed already");
            let mut report = previous.ok_or("no review")?.report;
            report.reused = true;
            return Ok(report);
        }
        Plan::Full => (format!("Review `git diff {base} {head}`."), Vec::new()),
        Plan::Since(since) => (
            format!(
                "The whole change is `git diff {base} {head}`. An earlier review read it up to {since}, and what it read is settled. Review only what the author did since: `git diff {since} {head}`, without what came from dev by a merge. That includes lines and files the author put back to dev's version: ask what relied on them. Check too that its merges of dev kept dev's changes. A new finding must come from that work."
            ),
            previous.as_ref().map(Memory::open).unwrap_or_default(),
        ),
    };
    eprintln!("review: {scope} {} open findings", open.len());
    let about = format!("{scope}\n\nAuthor's description:\n{title}\n{body}");
    let report = judge(&about, open, |prompt, rulings| {
        ask(root, prompt, rulings).or_else(|error| {
            eprintln!("{error}\nreview: asking once more");
            ask(root, prompt, rulings)
        })
    })?;
    Memory::next(previous.as_ref(), head, patch, report.clone()).save(root, &subject.branch)?;
    Ok(report)
}

/// The findings as a numbered list for a session that rules on them.
fn numbered(findings: &[Finding]) -> String {
    let line = |(i, f): (usize, &Finding)| format!("\n{}. {}: {}", i + 1, f.severity, f.detail);
    findings.iter().enumerate().map(line).collect()
}

/// `ask` runs a fresh session, which must rule on as many findings as its second argument says.
fn judge(
    about: &str,
    open: Vec<Finding>,
    mut ask: impl FnMut(&str, usize) -> Result<Report, String>,
) -> Result<Report, String> {
    let fixes = if open.is_empty() {
        String::new()
    } else {
        format!(
            "\n\nFirst check whether the change now settles each finding of the earlier review. `stands` is false when it is fixed, or when the rules above make it minor at most. {RULE}{}",
            numbered(&open)
        )
    };
    let prompt = format!("{RULES}\n{ANSWER}{fixes}\n\n{about}");
    let mut report = ask(&prompt, open.len())?;
    let asked = open.len();
    let (mut serious, minor): (Vec<_>, Vec<_>) =
        report.findings.drain(..).partition(Finding::serious);
    report.findings = minor;
    if !serious.is_empty() {
        let prompt = format!(
            "{RULES}\n{ANSWER}\n\nAnother reviewer says the findings below must block this change. Check each against the code on your own and trace its trigger. `stands` is true only when this change introduces the defect and it is critical or major by the rules above. Report no findings of your own. {RULE}{}\n\n{about}",
            numbered(&serious)
        );
        for ruling in ask(&prompt, serious.len())?.rulings {
            let finding = &mut serious[ruling.id - 1];
            if !ruling.stands {
                finding.severity = "minor".into();
                finding.test_integrity = false;
                finding.detail += &format!(" Second check: {}", ruling.evidence);
            }
        }
        report.findings.extend(serious);
    }
    let mut left = 0;
    for ruling in std::mem::take(&mut report.rulings) {
        if ruling.stands {
            left += 1;
            let mut finding = open[ruling.id - 1].clone();
            finding.detail += &format!(" Still open: {}", ruling.evidence);
            report.findings.push(finding);
        }
    }
    if asked > 0 {
        report.summary += &format!(" {} of {asked} earlier findings are settled.", asked - left);
    }
    // The findings decide: a grade cannot block without one, nor pass with one.
    report.grade = if report.findings.iter().any(Finding::serious) {
        report.grade.min(6)
    } else {
        report.grade.max(7)
    };
    Ok(report)
}

fn ask(root: &Path, prompt: &str, rulings: usize) -> Result<Report, String> {
    let mut command = reviewer(
        std::env::var("SHIP_REVIEWER").ok().as_deref(),
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .any(|dir| dir.join("codex").is_file()),
    )?;
    command
        .current_dir(root)
        .env("AOE_AGENT_ROLE", "reviewer")
        .arg(prompt);
    let output = capture_command(command, Duration::from_secs(1800), &Cancellation::default());
    if !matches!(output.exit, CaptureExit::Success) {
        return Err(format!(
            "independent review failed ({:?}): {}",
            output.exit,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Report::parse(&answer(&output.stdout)?)?.ruling_on(rulings)
}

/// A fresh read-only session: the one `SHIP_REVIEWER` names, else Codex where it is installed, else Claude.
/// Codex can read outside the checkout but has no network, and starts without this shell's variables.
fn reviewer(name: Option<&str>, codex: bool) -> Result<Command, String> {
    let default = if codex { "codex" } else { "claude" };
    let name = name.filter(|name| !name.is_empty()).unwrap_or(default);
    let (program, args): (_, &[&str]) = match name {
        "codex" => (
            "codex",
            &[
                "exec",
                "--ephemeral",
                "--ignore-user-config",
                "--sandbox",
                "read-only",
                "--model",
                "gpt-6.3-astra",
                "--config",
                "model_reasoning_effort=\"medium\"",
                "--config",
                "shell_environment_policy.inherit=\"core\"",
            ],
        ),
        "claude" => (
            "claude",
            &[
                "-p",
                "--output-format",
                "json",
                "--max-turns",
                "60",
                "--model",
                "claude-sonnet-5-6",
                "--effort",
                "high",
                "--tools",
                "Read,Grep,Glob,Bash",
                "--permission-mode",
                "dontAsk",
                "--allowedTools=Read,Grep,Glob,Bash(git diff:*),Bash(git show:*),Bash(git log:*)",
            ],
        ),
        other => return Err(format!("SHIP_REVIEWER is codex or claude, not {other}")),
    };
    let mut command = Command::new(program);
    command.args(args);
    Ok(command)
}

/// Codex prints the last message alone, Claude wraps it in a result record.
fn answer(stdout: &[u8]) -> Result<String, String> {
    let text = String::from_utf8_lossy(stdout);
    let Ok(record) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Ok(text.into_owned());
    };
    let Some(result) = record["result"].as_str() else {
        return Ok(text.into_owned());
    };
    if record["is_error"] == true {
        return Err(format!("review error: {result}"));
    }
    Ok(result.to_owned())
}

#[cfg(test)]
mod tests;
