//! The revert lane (docs/lanes.md#revert): a red `dev` is reverted in minutes,
//! not hours. `make revert PR=N` writes the commit on a `revert/N` branch;
//! `make ship` then checks, without a model, that the change is exactly the
//! inverse of pull request N's merge commit and that `dev` turned red after it,
//! and answers the review with that rule check. Anything else (one extra line,
//! a green `dev`, a culprit merged before the last green run) gets the normal
//! review, never a refusal.
use crate::{review::Report, ship::git};
use serde_json::Value;
use std::path::Path;

pub(crate) type Result<T> = std::result::Result<T, String>;

/// The model name a rule check records in place of a reviewer's.
pub(crate) const RULE_MODEL: &str = "rule-check";

/// The pull request a `revert/N` branch reverts.
pub(crate) fn number(branch: &str) -> Option<u64> {
    branch
        .strip_prefix("revert/")?
        .parse()
        .ok()
        .filter(|n| *n > 0)
}

/// Reads of GitHub, as a function so the tests can answer them.
pub(crate) type Api<'a> = dyn Fn(&[&str]) -> Result<Value> + 'a;

/// The merge commit of pull request `number`, merged into `dev`.
pub(crate) fn merge_commit(api: &Api, number: u64) -> Result<(String, String)> {
    let pr = api(&[
        "pr",
        "view",
        &number.to_string(),
        "--json",
        "state,baseRefName,mergeCommit,title",
    ])?;
    let field = |name: &str| pr.get(name).and_then(Value::as_str).unwrap_or("");
    if field("state") != "MERGED" || field("baseRefName") != "dev" {
        return Err(format!("#{number} is not a pull request merged into dev"));
    }
    let sha = pr
        .pointer("/mergeCommit/oid")
        .and_then(Value::as_str)
        .ok_or(format!("#{number} names no merge commit"))?;
    Ok((sha.to_owned(), field("title").to_owned()))
}

/// The head of the last green run and whether the latest run is red, from the
/// completed runs of `ci.yml` on `dev` (pushes and the daily run), newest first.
pub(crate) fn dev_state(runs: &Value) -> (Option<String>, bool) {
    let finished: Vec<&Value> = runs
        .get("workflow_runs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|r| {
            matches!(
                r.get("event").and_then(Value::as_str),
                Some("push" | "schedule")
            )
        })
        .filter(|r| {
            matches!(
                r.get("conclusion").and_then(Value::as_str),
                Some("success" | "failure")
            )
        })
        .collect();
    let red = finished
        .first()
        .is_some_and(|r| r.get("conclusion").and_then(Value::as_str) == Some("failure"));
    let green = finished
        .iter()
        .find(|r| r.get("conclusion").and_then(Value::as_str) == Some("success"))
        .and_then(|r| r.get("head_sha")?.as_str().map(str::to_owned));
    (green, red)
}

/// Why `sha` may be reverted without a model review: `dev` is red now and `sha`
/// landed after the last green run, so it is among the commits that can have
/// turned it red. The state comes from the Actions API, not from an issue a
/// session can edit.
pub(crate) fn culprit(root: &Path, api: &Api, repository: &str, sha: &str) -> Result<String> {
    let runs = api(&[
        "api",
        &format!(
            "repos/{repository}/actions/workflows/ci.yml/runs?branch=dev&status=completed&per_page=30"
        ),
    ])?;
    let (green, red) = dev_state(&runs);
    if !red {
        return Err("dev is not red: the latest finished run of ci.yml on dev passed".into());
    }
    let green = green.ok_or("no green run of ci.yml on dev among the last 30")?;
    let after =
        git::git(root, &["merge-base", "--is-ancestor", &green, sha]).is_ok() && green != sha;
    if !after {
        return Err(format!(
            "{} landed before the last green run ({})",
            short(sha),
            short(&green)
        ));
    }
    Ok(format!(
        "dev is red since the last green run at {}",
        short(&green)
    ))
}

fn short(sha: &str) -> &str {
    &sha[..12.min(sha.len())]
}

/// Whether `merge_base..head` is exactly the inverse of `sha`'s own change:
/// the same patch identity (changed bytes exact, context ignored) as `sha..sha^`.
pub(crate) fn exact_inverse(root: &Path, merge_base: &str, head: &str, sha: &str) -> Result<bool> {
    let ours = git::patch_identity(root, merge_base, head).map_err(|e| e.to_string())?;
    let inverse = git::patch_identity(root, sha, &format!("{sha}^")).map_err(|e| e.to_string())?;
    Ok(!ours.is_empty() && ours == inverse)
}

/// The rule check of a `revert/N` branch: `Ok` with what it checked, or the
/// reason it does not hold (the change then gets the normal review).
pub(crate) fn check(
    root: &Path,
    api: &Api,
    repository: &str,
    branch: &str,
    merge_base: &str,
    head: &str,
) -> Result<String> {
    let number = number(branch).ok_or("not a revert/<number> branch")?;
    let (sha, _) = merge_commit(api, number)?;
    if !exact_inverse(root, merge_base, head, &sha)? {
        return Err(format!(
            "the change is not exactly the inverse of #{number} ({})",
            short(&sha)
        ));
    }
    let why = culprit(root, api, repository, &sha)?;
    Ok(format!(
        "exact revert of #{number} ({}); {why}",
        short(&sha)
    ))
}

/// The report a passing rule check gives in place of a review: grade 10, no
/// reviewer, no round, its summary saying what was checked. Every later step
/// of `make ship` (description, status, marker, auto-merge) reads it as it
/// reads a review. It is never stored, so no later ship reuses it: each ship
/// checks the rule again, and a `dev` turned green meanwhile means a review.
pub(crate) fn report(
    root: &Path,
    evidence: &crate::ship::evidence::Evidence,
    tier: crate::review::Tier,
    task: &str,
    checked: &str,
) -> Result<Report> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let report = Report {
        version: 1,
        head: evidence.head.clone(),
        branch: evidence.branch.clone(),
        base: evidence.base.clone(),
        merge_base: evidence.merge_base.clone(),
        tier: tier.name().into(),
        floor: crate::review::floor(root)
            .map_err(|e| e.to_string())?
            .name()
            .into(),
        runtime: "none".into(),
        runtime_fallback: false,
        model: RULE_MODEL.into(),
        effort: "none".into(),
        personas: vec![],
        rounds: 0,
        findings: vec![],
        written_grade: 10,
        grade: 10,
        summary: format!("Revert lane rule check, no model review: {checked}."),
        failures: vec![],
        merge_grade: crate::review::config::Config::load(root)
            .map_err(|e| e.to_string())?
            .merge_grade,
        started: now,
        finished: now,
        closing: false,
        change_fingerprint: None,
        policy_fingerprint: Report::policy_fingerprint_at(root, &evidence.base, tier.name()).ok(),
        reused_from: None,
        task_fingerprint: Report::effective_task(root, &evidence.head, task)
            .ok()
            .map(|t| Report::task_fingerprint(&t)),
        note: None,
        decision: Some(format!("review: revert lane rule check — {checked}")),
        base_branch: evidence.base_branch.clone(),
        increment: None,
    };
    Ok(report)
}
