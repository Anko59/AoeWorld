//! The prompts of a plan review: the shared preamble, one lens each, the
//! Story and the plan. The answer goes between the AOE-REVIEW markers as JSON,
//! in the same finding shape as a code review.
use super::{Subject, lenses};
use crate::review::{
    prompt::{PROMPT_LIMIT, cut},
    protocol::{BEGIN, END, Finding},
    trusted,
};
use std::path::Path;

/// The answer shape shown to reviewers is deliberately not valid JSON.
const SCHEMA: &str = r#"{"grade": <1-10>, "summary": "<at most two plain lines>", "findings": [{"file": "<plan section>", "line": <number or null>, "severity": "<critical|major|minor|nit>", "category": "<spec|design|measure|tasks|performance|maintainability>", "claim": "<one sentence>", "trigger": "<the quoted sentence or the missing part>", "expected_vs_actual": "<what the owner's words, the code or a document say vs what the plan says>", "evidence": "<file:line or quoted requirement>"}, <…>]}"#;

fn subject_text(subject: &Subject) -> String {
    format!(
        "## The Story\n\n{}\n\n## The plan (`{}`)\n\n{}\n",
        cut(subject.story.trim(), 20_000),
        subject.path,
        cut(subject.plan.trim(), 40_000)
    )
}

fn lens_text(root: &Path, lens: &str, experiment: bool) -> Result<(String, String), String> {
    if !lenses(experiment).contains(&lens) {
        return Err(format!("{lens} is not a plan lens"));
    }
    Ok((
        trusted(root, "gates/review/plan.md")?,
        trusted(root, &format!("gates/review/lenses/{lens}.md"))?,
    ))
}

fn fit(prompt: String) -> Result<String, String> {
    if prompt.len() > PROMPT_LIMIT {
        return Err(format!(
            "the plan review prompt is {} bytes (limit {PROMPT_LIMIT}): shorten the plan",
            prompt.len()
        ));
    }
    Ok(prompt)
}

/// Round 1: the lens reads the plan blind and grades it.
pub(super) fn first(root: &Path, lens: &str, subject: &Subject) -> Result<String, String> {
    let (preamble, angle) = lens_text(root, lens, subject.experiment)?;
    fit(format!(
        "{preamble}\n\n{angle}\n\n{}\n## Your answer\n\nInvestigate, then end your reply with exactly one JSON object between the markers, nothing else after it:\n\n{BEGIN}\n{SCHEMA}\n{END}\n\nAn empty findings list is a good answer.\n",
        subject_text(subject)
    ))
}

/// Round 2: the lens votes on the findings the other lenses made.
pub(super) fn cross(
    root: &Path,
    lens: &str,
    subject: &Subject,
    findings: &[&Finding],
) -> Result<String, String> {
    let (preamble, angle) = lens_text(root, lens, subject.experiment)?;
    let limit = (30_000 / findings.len().max(1)).min(1_500);
    let mut listing = String::new();
    for finding in findings {
        let r = &finding.reported;
        listing.push_str(&format!(
            "### {} ({:?})\n- where: {}\n- claim: {}\n- trigger: {}\n- expected vs actual: {}\n- evidence: {}\n\n",
            finding.id,
            r.severity,
            cut(&r.file, limit),
            cut(&r.claim, limit),
            cut(&r.trigger, limit),
            cut(&r.expected_vs_actual, limit),
            cut(&r.evidence, limit)
        ));
    }
    fit(format!(
        "{preamble}\n\n{angle}\n\n{}\n## Round 2: vote on the other reviewers' findings\n\nAssume each finding below is wrong until the plan, the code or the owner's words prove it right. Do not agree for its own sake and do not refute for its own sake. Vote on every finding: `upheld`, `partial` (real but a different severity or scope), `refuted` (cite what disproves it) or `unverifiable`. New findings are not accepted.\n\n{listing}## Your answer\n\nEnd your reply with exactly one JSON object between the markers:\n\n{BEGIN}\n{{\"verdicts\": [{{\"id\": \"<finding id>\", \"verdict\": \"<upheld|partial|refuted|unverifiable>\", \"evidence\": \"<why>\"}}, <one per finding>]}}\n{END}\n",
        subject_text(subject)
    ))
}
