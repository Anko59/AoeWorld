//! Reviewer sessions: the real runner or scripted answers in tests, and the
//! one retry an answered-but-unreadable session gets.
use super::{
    Result, add_findings, config, increment, prompt,
    protocol::{Answer, Finding},
    runner,
};
use crate::agents::Runtime;
use std::path::Path;

/// Asks reviewer sessions: the real runner, or scripted answers in tests.
pub(crate) trait Ask: Sync {
    fn all(&self, prompts: Vec<String>) -> Vec<std::result::Result<String, String>>;

    fn runtime_fallback(&self) -> bool {
        false
    }

    /// The same, on the runtime's strong model (the arbiter's). Scripted
    /// answers in tests need not tell the two apart.
    fn strong(&self, prompts: Vec<String>) -> Vec<std::result::Result<String, String>> {
        self.all(prompts)
    }
}

/// An `Ask` whose sessions all run on the strong model, so the arbiter gets
/// the same retry of an unreadable answer as every other session.
pub(super) struct Strong<'a>(pub(super) &'a dyn Ask);

impl Ask for Strong<'_> {
    fn all(&self, prompts: Vec<String>) -> Vec<std::result::Result<String, String>> {
        self.0.strong(prompts)
    }
}

/// Ask every prompt; a session that answered but whose answer cannot be read
/// is asked once more, told why (a crashed or timed-out session is not).
/// Answers come back in prompt order.
pub(super) fn ask_checked(
    ask: &dyn Ask,
    prompts: Vec<String>,
    readable: impl Fn(&str) -> std::result::Result<(), String>,
) -> Vec<std::result::Result<String, String>> {
    let check = |answer: &std::result::Result<String, String>| match answer {
        Ok(text) => readable(text),
        Err(error) => Err(error.clone()),
    };
    let mut answers = ask.all(prompts.clone());
    let retry: Vec<(usize, String)> = answers
        .iter()
        .enumerate()
        .filter(|(_, answer)| match answer {
            Ok(_) => true,
            Err(error) => error.starts_with(runner::NO_ANSWER),
        })
        .filter_map(|(i, answer)| check(answer).err().map(|e| (i, e)))
        .collect();
    if retry.is_empty() {
        return answers;
    }
    let again = ask.all(
        retry
            .iter()
            .map(|(i, error)| {
                let error: String = error.chars().take(300).collect();
                format!(
                    "{}\n\n## Your previous answer could not be read\n\n{error}\n\nAnswer again: end with exactly one valid JSON object between the markers.\n",
                    prompts[*i]
                )
            })
            .collect(),
    );
    for ((i, first), answer) in retry.into_iter().zip(again) {
        answers[i] = match check(&answer) {
            Ok(()) => answer,
            Err(second) => Err(format!("{first}; asked again: {second}")),
        };
    }
    answers
}

pub(super) fn readable_answer(text: &str) -> std::result::Result<(), String> {
    serde_json::from_str::<Answer>(text)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

// A blind or closing review must explicitly return its findings, even when empty.
pub(super) fn readable_audit(text: &str) -> std::result::Result<(), String> {
    let answer = serde_json::from_str::<Answer>(text).map_err(|e| e.to_string())?;
    if serde_json::from_str::<serde_json::Value>(text)
        .map_err(|e| e.to_string())?
        .get("findings")
        .is_none()
    {
        return Err("include findings, even when empty".into());
    }
    let mut ids = std::collections::BTreeSet::new();
    for vote in answer.verdicts {
        if vote.evidence.trim().is_empty() || !ids.insert(vote.id.clone()) {
            return Err(format!(
                "give exactly one verdict with evidence for {}",
                vote.id
            ));
        }
    }
    Ok(())
}

pub(super) struct Live<'a> {
    pub(super) runtime: Runtime,
    pub(super) root: &'a Path,
    pub(super) model: config::Model,
    pub(super) strong: config::Model,
    pub(super) fallback: Option<(Runtime, config::Model, config::Model)>,
    pub(super) used: std::sync::atomic::AtomicBool,
}

impl Ask for Live<'_> {
    fn runtime_fallback(&self) -> bool {
        self.used.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn all(&self, prompts: Vec<String>) -> Vec<std::result::Result<String, String>> {
        runner::ask_all(
            self.runtime,
            self.root,
            &self.model,
            self.fallback.as_ref().map(|(r, m, _)| (*r, m)),
            prompts,
            &self.used,
        )
    }

    fn strong(&self, prompts: Vec<String>) -> Vec<std::result::Result<String, String>> {
        runner::ask_all(
            self.runtime,
            self.root,
            &self.strong,
            self.fallback.as_ref().map(|(r, _, m)| (*r, m)),
            prompts,
            &self.used,
        )
    }
}

/// Round 1: every persona reviews the change blind.
pub(super) fn blind_round(
    root: &Path,
    personas: &[String],
    subject: &prompt::Subject,
    ask: &dyn Ask,
    findings: &mut Vec<Finding>,
    failures: &mut Vec<String>,
    filter: &mut increment::Filter,
) -> Result<()> {
    let prompts = personas
        .iter()
        .map(|p| prompt::first_round(root, p, subject))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    for (reviewer, answer) in ask_checked(ask, prompts, readable_audit)
        .into_iter()
        .enumerate()
    {
        match answer
            .and_then(|text| serde_json::from_str::<Answer>(&text).map_err(|e| e.to_string()))
        {
            Ok(answer) => {
                let inside = filter.admit(answer.findings);
                add_findings(findings, reviewer, 1, inside)
            }
            Err(error) => failures.push(format!("round 1, {}: {error}", personas[reviewer])),
        }
    }
    Ok(())
}

/// Check carried blockers individually, then add new defects independently.
/// A new blocker must never inherit a nearby prior's refutation.
pub(super) fn closing_round(
    root: &Path,
    subject: &prompt::Subject,
    ask: &dyn Ask,
    findings: &mut Vec<Finding>,
    failures: &mut Vec<String>,
    filter: &mut increment::Filter,
) -> Result<()> {
    use super::protocol::{self, Cast, Severity};
    let prompt = prompt::closing(root, subject, findings)?;
    let answer = ask_checked(ask, vec![prompt], readable_audit)
        .pop()
        .unwrap_or_else(|| Err("no answer".into()))
        .and_then(|text| serde_json::from_str::<Answer>(&text).map_err(|e| e.to_string()));
    let answer = match answer {
        Ok(answer) => answer,
        Err(error) => {
            failures.push(format!("closing verifier: {error}"));
            return Ok(());
        }
    };
    for finding in findings.iter_mut() {
        if let Some(v) = answer.verdicts.iter().find(|v| v.id == finding.id) {
            finding.votes.push(Cast {
                reviewer: 0,
                round: 1,
                vote: v.verdict,
                evidence: v.evidence.clone(),
            });
        } else {
            failures.push(format!("closing verifier: no vote on {}", finding.id));
        }
    }
    let serious = answer
        .findings
        .into_iter()
        .filter(|f| f.severity <= Severity::Major)
        .collect();
    add_findings(findings, 0, 1, filter.admit(serious));
    for f in findings {
        f.status = protocol::status(f, 1);
    }
    Ok(())
}
