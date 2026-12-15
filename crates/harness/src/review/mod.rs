//! Tiered adversarial review (docs/review.md). Reviewers with distinct
//! personas work blind. A strong verifier rules on all serious findings in
//! one session. Closing reviews audit the fixes directly. Reports are stored
//! next to the ship evidence, keyed by commit, where agents cannot write.
mod arbiter;
pub(crate) mod base;
pub(crate) mod closing;
mod cluster;
pub(crate) mod config;
mod entry;
pub(crate) mod increment;
pub(crate) mod plans;
mod prompt;
pub(crate) mod protocol;
mod report;
mod reuse;
pub(crate) use reuse::{Reuse, announce, take_announced};
mod runner;
mod session;
#[cfg(test)]
mod tests;
mod trusted;

use crate::{agents::Runtime, gates::registry::Registry, ship::git};
pub(crate) use closing::Plan;
use config::Config;
pub(crate) use config::Tier;
#[cfg(test)]
pub(crate) use entry::review_on_base;
pub(crate) use entry::{execute, review, review_for_branch};
pub(crate) use increment::Increment;
use protocol::{Finding, Status};
pub(crate) use report::{Report, history};
pub(crate) use session::Ask;
use session::{Live, blind_round};
use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
pub(crate) use trusted::trusted;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(clap::Subcommand)]
pub(crate) enum Commands {
    /// Review HEAD against origin/dev or SHIP_BASE (a local parent is allowed).
    /// `make review`: REVIEW_TIER, REVIEW_RUNTIME, REVIEW_TASK.
    Review {
        /// Print ship's stored-review decision; no reviewer, gates or approval write.
        #[arg(long)]
        explain: bool,
        /// Defaults to REVIEW_TIER, then to the floor.
        #[arg(long, value_enum)]
        tier: Option<Tier>,
        /// Defaults to REVIEW_RUNTIME, then to claude.
        #[arg(long, value_enum)]
        runtime: Option<Runtime>,
        /// File holding the task: the request, issue or PR description
        /// (REVIEW_TASK).
        #[arg(long)]
        task: Option<PathBuf>,
    },
    /// Print the lowest review tier the change allows.
    ReviewFloor,
}

fn changed_classification(
    root: &Path,
    config: &Config,
) -> Result<(String, String, crate::gates::registry::Classification)> {
    let (base, merge_base) = git::base(root, &base::current(), false)?;
    let changed = git::changed(root, &merge_base)?;
    Ok((base, merge_base, classification_of(root, config, &changed)?))
}

fn classification_of(
    root: &Path,
    config: &Config,
    changed: &[String],
) -> Result<crate::gates::registry::Classification> {
    let registry = Registry::parse(trusted(root, "gates/registry.json")?.as_bytes())?;
    // A misspelt floor would silently give the low tier.
    let known: std::collections::BTreeSet<&str> = registry
        .suites
        .iter()
        .map(|s| s.id.as_str())
        .chain(["tooling"])
        .collect();
    if let Some(unknown) = config.floors.keys().find(|k| !known.contains(k.as_str())) {
        return Err(format!("gates/review.json: floor for unknown suite `{unknown}`").into());
    }
    Ok(config.classify(&registry, changed))
}

/// The lowest tier that the change to `files` alone allows.
pub(crate) fn floor_of(root: &Path, files: &[String]) -> Result<Tier> {
    let config = Config::load(root)?;
    Ok(config.floor(&classification_of(root, &config, files)?.suites))
}

pub(crate) fn floor(root: &Path) -> Result<Tier> {
    Ok(floor_why(root)?.0)
}

/// The floor and why: each suite that sets it and what selected that suite,
/// so a tier that rose with one file (`gates/review.json` selects `everything`) says so.
pub(crate) fn floor_why(root: &Path) -> Result<(Tier, String)> {
    let config = Config::load(root)?;
    let (_, _, classification) = changed_classification(root, &config)?;
    let tier = config.floor(&classification.suites);
    Ok((tier, config.floor_reason(tier, &classification)))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Facts every reviewer gets, computed without a model. A git failure stops
/// the review: reviewers must never be told "no tests changed" by mistake.
pub(crate) fn facts(root: &Path, merge_base: &str) -> Result<String> {
    let diff = git::git(root, &["diff", merge_base, "HEAD", "--", "."])?;
    let added: Vec<&str> = diff
        .lines()
        .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
        .collect();
    let count = |needle: &str| added.iter().filter(|l| l.contains(needle)).count();
    let numstat = git::git(root, &["diff", "--numstat", merge_base, "HEAD"])?;
    let (mut test_lines, mut other_lines) = (0usize, 0usize);
    let mut sensitive = Vec::new();
    for line in numstat.lines() {
        let mut parts = line.split('\t');
        let added: usize = parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
        let path = parts.nth(1).unwrap_or_default();
        if crate::agents::is_test_path(&path.to_ascii_lowercase()) {
            test_lines += added;
        } else {
            other_lines += added;
        }
        if path.starts_with(".github/")
            || path.starts_with("gates/")
            || path.starts_with("baselines/")
        {
            sensitive.push(path.to_owned());
        }
    }
    Ok(format!(
        "- lines added: {test_lines} in tests, {other_lines} elsewhere\n- added lines containing `#[ignore]`: {}, `unsafe`: {}, `.unwrap(`: {}, `cfg(test)`: {}\n- changed CI, gate or baseline files: {}\n",
        count("#[ignore]"),
        count("unsafe"),
        count(".unwrap("),
        count("cfg(test)"),
        if sensitive.is_empty() {
            "none".to_owned()
        } else {
            sensitive.join(", ")
        },
    ))
}

#[cfg(test)]
pub(crate) fn review_with(
    root: &Path,
    tier: Tier,
    runtime: Runtime,
    task: &str,
    plan: &Plan,
    ask: &dyn Ask,
) -> Result<Report> {
    let branch = git::branch(root).unwrap_or_default();
    let policy = entry::Policy::pin(root, None, tier, runtime, plan)?;
    review_with_branch(root, &branch, tier, &policy, task, plan, ask)
}

/// Review under `policy`, pinned by the caller before it chose the model.
fn review_with_branch(
    root: &Path,
    branch: &str,
    tier: Tier,
    policy: &entry::Policy,
    task: &str,
    plan: &Plan,
    ask: &dyn Ask,
) -> Result<Report> {
    let policy_fingerprint = Report::policy_fingerprint_at(root, &policy.commit, tier.name())?;
    let (config, runtime) = (&policy.config, policy.runtime);
    let (base, merge_base, classification) = changed_classification(root, config)?;
    let minimum = config.floor(&classification.suites);
    if tier < minimum {
        return Err(format!(
            "this change needs at least a {} review, not {}: {}",
            minimum.name(),
            tier.name(),
            config.floor_reason(minimum, &classification)
        )
        .into());
    }
    // Reviewers read the working tree: it must be the commit under review.
    if !git::git(root, &["status", "--porcelain"])?.is_empty() {
        return Err("commit or stash your changes first: reviewers read the working tree, and the review is of HEAD".into());
    }
    let head = git::git(root, &["rev-parse", "HEAD"])?;
    // The commits after an approved one: only they are judged.
    let (view, scope_note, facts_from) = match plan {
        Plan::Increment(increment) => {
            let (files, diff) = increment::view(root, &merge_base, &increment.scope)?;
            let from = match &increment.scope {
                increment::Scope::Since(since) => since.clone(),
                increment::Scope::Files(_) => merge_base.clone(),
            };
            let note = prompt::scope_note(increment, &files, &from);
            (Some((files, diff)), note, from)
        }
        _ => (None, String::new(), merge_base.clone()),
    };
    let mut filter =
        increment::Filter::new(view.as_ref().map(|(_, diff)| increment::Lines::of(diff)));
    let task_text = Report::effective_task(root, &head, task)?;
    let subject = prompt::Subject {
        head: head.clone(),
        merge_base: merge_base.clone(),
        task: task_text.clone(),
        stat: match &view {
            Some((files, _)) => increment::stat(root, &facts_from, files)?,
            None => git::git(root, &["diff", "--stat", &merge_base, "HEAD"])?,
        },
        // A closing review audits the fixes since the last reviewed commit.
        diff: match (plan, view) {
            (Plan::Closing { since, .. }, _) => increment::since_diff(root, &merge_base, since)?,
            (_, Some((_, diff))) => diff,
            _ => git::git(root, &["diff", &merge_base, "HEAD"])?,
        },
        facts: facts(root, &facts_from)?,
        scope: scope_note,
    };
    let closing = plan.closing_style();
    let tier_config = config.tiers[&tier].clone();
    let model = policy.model.clone();
    let mut personas = if closing {
        vec!["correctness".into()]
    } else {
        tier_config.personas.clone()
    };
    // A Task of a planned Story is also checked against the plan
    // (docs/plans/README.md): one more reviewer, whose task text holds the plan.
    let mut subject = subject;
    let conformance = if closing {
        None
    } else {
        crate::planning::plan::conform::for_ship(root)
    };
    crate::planning::plan::conform::apply(conformance.as_ref(), &mut personas, &mut subject.task);
    let started = now();
    let mut findings: Vec<Finding> = Vec::new();
    let mut failures = Vec::new();
    let detail = |round: u32, kind: &str| serde_json::json!({"tier":tier.name(),"round":round,"kind":kind,"closing":closing});
    let mut rounds = 1;
    if closing {
        if let Plan::Closing { prior, .. } = plan {
            findings = prior.clone();
        }
        let event = detail(1, "closing");
        crate::timeline::mark(root, "review-round", "start", event.clone());
        session::closing_round(
            root,
            &subject,
            ask,
            &mut findings,
            &mut failures,
            &mut filter,
        )?;
        crate::timeline::mark(root, "review-round", "end", event);
    } else {
        let event = detail(1, "blind");
        crate::timeline::mark(root, "review-round", "start", event.clone());
        blind_round(
            root,
            &personas,
            &subject,
            ask,
            &mut findings,
            &mut failures,
            &mut filter,
        )?;
        cluster::merge(&mut findings);
        crate::timeline::mark(root, "review-round", "end", event);
        for finding in &mut findings {
            if finding.reported.severity > protocol::Severity::Major {
                finding.status = Status::Advisory;
            }
        }
        if failures.is_empty() && findings.iter().any(|f| f.status == Status::Disputed) {
            rounds = 2;
            let event = detail(rounds, "verify");
            crate::timeline::mark(root, "review-round", "start", event.clone());
            arbiter::rule(root, &subject, &mut findings, ask, &mut failures)?;
            crate::timeline::mark(root, "review-round", "end", event);
        }
    }
    let written_grade = protocol::cap(&findings);
    let (grade, summary) = if failures.is_empty() {
        (
            written_grade,
            "The score reflects the severity of standing findings.",
        )
    } else {
        (
            1,
            "Review incomplete. At least one reviewer did not return a usable answer.",
        )
    };
    let change_fingerprint = git::change_fingerprint(root, &base::current(), &head)
        .ok()
        .map(|(_, fingerprint)| fingerprint);
    let report = Report {
        version: 1,
        head,
        branch: branch.to_owned(),
        base,
        merge_base,
        tier: tier.name().into(),
        floor: minimum.name().into(),
        runtime: config::runtime_key(runtime).into(),
        runtime_fallback: ask.runtime_fallback(),
        model: model.model,
        effort: model.effort,
        personas,
        rounds,
        findings,
        written_grade,
        grade,
        summary: summary.into(),
        failures,
        merge_grade: config.merge_grade,
        started,
        finished: now(),
        closing,
        change_fingerprint,
        policy_fingerprint: Some(policy_fingerprint),
        reused_from: None,
        // What the reviewers saw: the commit log stands in for an empty task.
        task_fingerprint: Some(Report::task_fingerprint(&task_text)),
        note: None,
        decision: reuse::take_announced(),
        base_branch: base::current(),
        increment: match plan {
            Plan::Increment(increment) => Some(Increment {
                outside: filter.outside,
                ..increment.clone()
            }),
            _ => None,
        },
    };
    report.store(root)?;
    Ok(report)
}

/// One past the highest `F<n>` in use, members included: `cluster::merge` removes
/// merged findings from the list, so its length no longer gives a free number.
pub(crate) fn next_number(findings: &[Finding]) -> usize {
    findings
        .iter()
        .flat_map(|f| std::iter::once(&f.id).chain(f.members.iter().map(|m| &m.id)))
        .filter_map(|id| id.strip_prefix('F')?.parse::<usize>().ok())
        .max()
        .unwrap_or(0)
        + 1
}

fn add_findings(
    findings: &mut Vec<Finding>,
    reviewer: usize,
    round: u32,
    reported: Vec<protocol::Reported>,
) {
    for reported in reported {
        let id = format!("F{}", next_number(findings));
        findings.push(Finding {
            id,
            reporter: reviewer,
            round,
            reported,
            votes: Vec::new(),
            status: Status::Disputed,
            members: Vec::new(),
        });
    }
}
