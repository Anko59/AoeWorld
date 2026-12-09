//! Plan review (docs/plans/README.md): three lenses (player experience,
//! maintainability, performance and scale) read a plan blind and grade it,
//! then vote on each other's findings. It reuses the code review's runtimes,
//! models, finding protocol, status and caps; a plan passes when every lens
//! grades at least [`PASS_GRADE`] and no finding blocks.
mod prompt;
#[cfg(test)]
mod tests;

use super::{
    Result, add_findings, cluster,
    config::{self, Tier},
    entry::Policy,
    protocol::{self, Answer, Cast, Finding, Reported, Status},
    session::{Ask, Live, ask_checked, readable_answer},
};
use crate::agents::Runtime;
use serde_json::{Value, json};
use std::path::Path;

/// The lenses, in report order; each is `gates/review/lenses/<name>.md`.
pub(crate) const LENSES: [&str; 3] = ["player-experience", "maintainability", "performance-scale"];
/// The one lens of an Experiment's plan (docs/planning.md#experiments): performance and method.
pub(crate) const EXPERIMENT_LENSES: [&str; 1] = ["performance-method"];

/// The lenses that read a plan: three for a Story's, one for an Experiment's.
pub(crate) fn lenses(experiment: bool) -> &'static [&'static str] {
    if experiment {
        &EXPERIMENT_LENSES
    } else {
        &LENSES
    }
}

/// The grade every lens must reach: higher than a code review's 7.
pub(crate) const PASS_GRADE: u8 = 8;

/// What the reviewers read.
pub(crate) struct Subject {
    pub(crate) path: String,
    pub(crate) plan: String,
    /// The Story's title and body.
    pub(crate) story: String,
    /// The plan is an Experiment's: one lens reads it.
    pub(crate) experiment: bool,
}

/// One lens's grade: as written, and as capped by its own findings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Lens {
    pub(crate) name: &'static str,
    pub(crate) written: u8,
    pub(crate) grade: u8,
    pub(crate) summary: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Verdict {
    pub(crate) lenses: Vec<Lens>,
    pub(crate) findings: Vec<Finding>,
    /// Sessions that gave no usable answer: the review is incomplete.
    pub(crate) failures: Vec<String>,
    pub(crate) runtime: String,
    pub(crate) model: String,
    /// The plan was an Experiment's (one lens).
    pub(crate) experiment: bool,
}

impl Verdict {
    pub(crate) fn passes(&self) -> bool {
        self.failures.is_empty()
            && self.lenses.len() == lenses(self.experiment).len()
            && self.lenses.iter().all(|l| l.grade >= PASS_GRADE)
            && !self.findings.iter().any(protocol::blocking)
    }

    /// The comment posted on the Story.
    pub(crate) fn markdown(&self, path: &str) -> String {
        let word = if self.passes() { "PASS" } else { "FAIL" };
        let mut out = format!(
            "**Plan review of `{path}`: {word}** (every lens at least {PASS_GRADE}/10, no blocking finding; {} on {})\n\n",
            self.runtime, self.model
        );
        for lens in &self.lenses {
            out.push_str(&format!(
                "- **{}**: {}/10{} — {}\n",
                lens.name,
                lens.grade,
                if lens.grade != lens.written {
                    format!(" (written {}, capped by its findings)", lens.written)
                } else {
                    String::new()
                },
                lens.summary.trim().replace('\n', " ")
            ));
        }
        out.push('\n');
        for status in [Status::Confirmed, Status::Disputed, Status::Refuted] {
            let list: Vec<&Finding> = self
                .findings
                .iter()
                .filter(|f| f.status == status)
                .collect();
            if list.is_empty() {
                continue;
            }
            out.push_str(&format!(
                "<details><summary>{status:?} findings ({})</summary>\n\n",
                list.len()
            ));
            for f in list {
                let r = &f.reported;
                out.push_str(&format!(
                    "- **{}** `{:?}` ({}) {} — {}\n  - trigger: {}\n  - expected vs actual: {}\n  - votes: {}\n",
                    f.id,
                    r.severity,
                    lenses(self.experiment).get(f.reporter).copied().unwrap_or("?"),
                    r.file,
                    r.claim,
                    r.trigger,
                    r.expected_vs_actual,
                    f.votes.iter().map(|v| format!("{:?}", v.vote)).collect::<Vec<_>>().join(", ")
                ));
            }
            out.push_str("\n</details>\n\n");
        }
        if !self.failures.is_empty() {
            out.push_str(&format!(
                "Incomplete review: {}\n",
                self.failures.join("; ")
            ));
        }
        out
    }
}

/// A lens answer: its grade, two lines and findings.
fn parse(text: &str) -> std::result::Result<(u8, String, Vec<Reported>), String> {
    let value: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let grade = value
        .get("grade")
        .and_then(Value::as_u64)
        .filter(|g| (1..=10).contains(g))
        .ok_or("`grade` must be a number from 1 to 10")?;
    let summary = value
        .get("summary")
        .and_then(Value::as_str)
        .ok_or("`summary` must be text")?
        .to_owned();
    let findings = json!({"findings": value.get("findings").cloned().unwrap_or_else(|| json!([]))});
    let answer: Answer = serde_json::from_str(&findings.to_string()).map_err(|e| e.to_string())?;
    Ok((grade as u8, summary, answer.findings))
}

fn readable(text: &str) -> std::result::Result<(), String> {
    parse(text).map(|_| ())
}

/// Round 1 (blind), then round 2 (votes), then the grades, through `ask`.
pub(crate) fn run(root: &Path, subject: &Subject, ask: &dyn Ask) -> Result<Verdict> {
    let names = lenses(subject.experiment);
    let mut verdict = Verdict {
        experiment: subject.experiment,
        ..Verdict::default()
    };
    let mut written: Vec<Option<(u8, String)>> = vec![None; names.len()];
    let prompts = names
        .iter()
        .map(|lens| prompt::first(root, lens, subject))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    for (i, answer) in ask_checked(ask, prompts, readable).into_iter().enumerate() {
        match answer.and_then(|text| parse(&text)) {
            Ok((grade, summary, reported)) => {
                add_findings(&mut verdict.findings, i, 1, reported);
                written[i] = Some((grade, summary));
            }
            Err(error) => verdict
                .failures
                .push(format!("round 1, {}: {error}", names[i])),
        }
    }
    cluster::merge(&mut verdict.findings);
    for finding in &mut verdict.findings {
        finding.status = protocol::status(finding, names.len());
    }
    let asked: Vec<usize> = (0..names.len())
        .filter(|i| written[*i].is_some() && crate::review::prompt::has_work(&verdict.findings, *i))
        .collect();
    if !asked.is_empty() {
        let mut prompts = Vec::new();
        let mut shown = Vec::new();
        for &i in &asked {
            let others: Vec<&Finding> = verdict
                .findings
                .iter()
                .filter(|f| !f.reported_by(i))
                .collect();
            prompts.push(prompt::cross(root, names[i], subject, &others)?);
            shown.push(others.iter().map(|f| f.id.clone()).collect::<Vec<_>>());
        }
        for ((i, ids), answer) in
            asked
                .into_iter()
                .zip(shown)
                .zip(ask_checked(ask, prompts, readable_answer))
        {
            match answer.and_then(|t| serde_json::from_str::<Answer>(&t).map_err(|e| e.to_string()))
            {
                Ok(answer) => {
                    let missing: Vec<&str> = ids
                        .iter()
                        .filter(|id| !answer.verdicts.iter().any(|v| &v.id == *id))
                        .map(String::as_str)
                        .collect();
                    if !missing.is_empty() {
                        verdict.failures.push(format!(
                            "round 2, {}: no vote on {}",
                            names[i],
                            missing.join(", ")
                        ));
                    }
                    for v in answer.verdicts {
                        if let Some(f) = verdict
                            .findings
                            .iter_mut()
                            .find(|f| f.id == v.id && ids.contains(&f.id))
                        {
                            f.votes.push(Cast {
                                reviewer: i,
                                round: 2,
                                vote: v.verdict,
                                evidence: v.evidence,
                            });
                        }
                    }
                }
                Err(error) => verdict
                    .failures
                    .push(format!("round 2, {}: {error}", names[i])),
            }
        }
        for finding in &mut verdict.findings {
            finding.status = protocol::status(finding, names.len());
        }
    }
    for (i, name) in names.iter().enumerate() {
        let (grade, summary) = written[i]
            .clone()
            .unwrap_or((1, "No usable answer; the review is incomplete.".to_owned()));
        let own: Vec<Finding> = verdict
            .findings
            .iter()
            .filter(|f| f.reported_by(i))
            .cloned()
            .collect();
        verdict.lenses.push(Lens {
            name,
            written: grade,
            grade: grade.min(protocol::cap(&own)),
            summary,
        });
    }
    Ok(verdict)
}

/// `run` on the real runtime: the high tier's model, pinned to origin/dev's
/// prompts and config like every review.
pub(crate) fn review(root: &Path, runtime: Runtime, subject: &Subject) -> Result<Verdict> {
    let judge = std::env::var(super::trusted::JUDGE_REV).ok();
    let policy = Policy::pin(
        root,
        judge.as_deref(),
        Tier::High,
        runtime,
        &super::Plan::Full,
    )?;
    let other = match runtime {
        Runtime::Codex => Some(Runtime::Claude),
        Runtime::Claude => Some(Runtime::Codex),
        _ => None,
    };
    let live = Live {
        runtime,
        root,
        model: policy.model.clone(),
        strong: policy.config.arbiter_model(runtime),
        fallback: other.map(|r| {
            (
                r,
                policy.config.fallback_model_for(Tier::High, r, false),
                policy.config.arbiter_model(r),
            )
        }),
        used: std::sync::atomic::AtomicBool::new(false),
    };
    let mut verdict = run(root, subject, &live)?;
    verdict.runtime = config::runtime_key(runtime).to_owned();
    verdict.model = format!("{} {}", policy.model.model, policy.model.effort);
    Ok(verdict)
}
