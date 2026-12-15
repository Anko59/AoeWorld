//! Reviewer prompts. Every reviewer gets the same frozen subject (task, diff,
//! deterministic facts). Verification and closing sessions also get the
//! findings to check. Answers go between the AOE-REVIEW markers as JSON.
use super::protocol::{BEGIN, END, Finding};
use std::path::Path;

/// Diff text beyond this is cut; reviewers read the files themselves.
const DIFF_LIMIT: usize = 90_000;
/// Every runner passes the prompt as one argument, and Linux refuses a single
/// argument over 128 KiB (MAX_ARG_STRLEN): stay well below it.
pub(crate) const PROMPT_LIMIT: usize = 120_000;
/// Each reported field shown to other reviewers is cut to this many bytes...
const FIELD_LIMIT: usize = 1_500;
/// ...and all findings shown in one prompt share this budget.
const LISTING_LIMIT: usize = 40_000;

/// The per-field budget when `count` fields share the listing.
pub(super) fn field_limit(count: usize) -> usize {
    FIELD_LIMIT.min(LISTING_LIMIT / count.max(1))
}

pub(crate) struct Subject {
    pub(crate) head: String,
    pub(crate) merge_base: String,
    pub(crate) task: String,
    pub(crate) stat: String,
    pub(crate) diff: String,
    pub(crate) facts: String,
    /// Non-empty for an increment: what is judged and what is not.
    pub(crate) scope: String,
}

/// The scope of a review of the commits added after an approved one.
pub(super) fn scope_note(increment: &super::Increment, files: &[String], from: &str) -> String {
    let shown: Vec<&str> = files.iter().take(40).map(String::as_str).collect();
    format!(
        "This branch was already reviewed and approved at `{}` ({}/10, {} tier). You review ONLY what came after it: a {}. Judge the diff below and nothing else. The approved code is read-only context: do not re-open it. A finding must cite a line of the diff below; a finding anywhere else is recorded as a note and can never block. Read the diff yourself with `git diff {} HEAD -- {}`.",
        &increment.approved[..12.min(increment.approved.len())],
        increment.grade,
        increment.tier,
        increment.sentence(),
        &from[..12.min(from.len())],
        shown.join(" ")
    )
}

/// Personas and preamble come from origin/dev, like the config.
pub(super) fn read(root: &Path, relative: &str) -> Result<String, String> {
    super::trusted(root, relative)
}

pub(super) fn cut(text: &str, limit: usize) -> &str {
    let mut end = limit.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Build a prompt around the subject, shrinking the diff until it fits.
pub(super) fn fit(subject: &Subject, build: impl Fn(&str) -> String) -> Result<String, String> {
    let mut limit = DIFF_LIMIT;
    loop {
        let prompt = build(&subject_text(subject, limit));
        if prompt.len() <= PROMPT_LIMIT {
            return Ok(prompt);
        }
        if limit == 0 {
            return Err(format!(
                "the review prompt is {} bytes even without the diff (limit {PROMPT_LIMIT})",
                prompt.len()
            ));
        }
        limit = limit.saturating_sub((prompt.len() - PROMPT_LIMIT).max(4_096));
    }
}

/// The task, file list and facts get a fixed budget each; the diff gets the rest.
const PART_LIMIT: usize = 20_000;

fn subject_text(subject: &Subject, diff_limit: usize) -> String {
    let part = |text: &str| {
        let text = text.trim();
        if text.len() > PART_LIMIT {
            format!("{}\n[cut here]", cut(text, PART_LIMIT))
        } else {
            text.to_owned()
        }
    };
    let mut diff = subject.diff.clone();
    if diff.len() > diff_limit {
        let mut cut = diff_limit;
        while !diff.is_char_boundary(cut) {
            cut -= 1;
        }
        diff.truncate(cut);
        diff.push_str("\n[diff cut here: read the remaining files with `git diff` yourself]\n");
    }
    let intro = if subject.scope.is_empty() {
        format!(
            "`git diff {}..{}` (run it yourself to read more):",
            &subject.merge_base[..12.min(subject.merge_base.len())],
            &subject.head[..12.min(subject.head.len())]
        )
    } else {
        part(&subject.scope)
    };
    format!(
        "## The task\n\n{}\n\n## The change\n\n{intro}\n\n```\n{}\n```\n\n```diff\n{diff}\n```\n\n## Deterministic facts (not findings)\n\n{}\n",
        part(&subject.task),
        part(&subject.stat),
        part(&subject.facts)
    )
}

/// The answer shapes shown to reviewers are deliberately not valid JSON
/// (`<…>` placeholders), so an echoed prompt can never pass as an answer.
const FINDINGS_SCHEMA: &str = r#"{"findings": [{"file": "<path>", "line": <number>, "severity": "<critical|major|minor|nit>", "category": "<correctness|spec|test_integrity|safety|performance|maintainability|scope>", "claim": "<one sentence>", "trigger": "<concrete input or sequence>", "expected_vs_actual": "<what should happen vs what does>", "evidence": "<file:line citations or quoted requirement>"}, <…>]}"#;

pub(crate) fn first_round(root: &Path, persona: &str, subject: &Subject) -> Result<String, String> {
    let preamble = read(root, "gates/review/preamble.md")?;
    let angle = read(root, &format!("gates/review/personas/{persona}.md"))?;
    fit(subject, |text| {
        format!(
            "{preamble}\n\n## Your angle\n\n{angle}\n\n{text}\n## Your answer\n\nInvestigate, then end your reply with exactly one JSON object between the markers, nothing else after it:\n\n{BEGIN}\n{FINDINGS_SCHEMA}\n{END}\n\nAn empty list (`{{\"findings\": []}}`) is a good answer.\n"
        )
    })
}

pub(crate) fn has_work(findings: &[Finding], reviewer: usize) -> bool {
    findings.iter().any(|f| !f.reported_by(reviewer))
}

pub(super) fn listing(findings: &[&Finding]) -> String {
    let mut listing = String::new();
    let reports: usize = findings.iter().map(|f| 1 + f.members.len()).sum();
    let limit = field_limit(reports * 6);
    for finding in findings {
        listing.push_str(&format!(
            "### {} ({:?})\n",
            finding.id, finding.reported.severity
        ));
        for r in
            std::iter::once(&finding.reported).chain(finding.members.iter().map(|m| &m.reported))
        {
            listing.push_str(&format!(
                "- where: {}{} ({})\n- claim: {}\n- trigger: {}\n- expected vs actual: {}\n- evidence: {}\n\n",
                cut(&r.file, limit),
                r.line.map(|l| format!(":{l}")).unwrap_or_default(),
                cut(&r.category, limit),
                cut(&r.claim, limit),
                cut(&r.trigger, limit),
                cut(&r.expected_vs_actual, limit),
                cut(&r.evidence, limit)
            ));
        }
    }
    listing
}

pub(super) fn closing(
    root: &Path,
    subject: &Subject,
    findings: &[Finding],
) -> Result<String, String> {
    let listing = listing(&findings.iter().collect::<Vec<_>>());
    let new = "You are the sole verifier. Check the diff against the task, including hostile inputs and test integrity. Report every new major or critical defect in the diff. Each finding needs file, line, severity, category, claim, trigger, expected_vs_actual and evidence. Use category `test_integrity` for weakened tests. Include findings even when empty.";
    let task = if !subject.scope.is_empty() {
        "Closing review of the commits added after an approved review. Audit only the diff above. The approved code is read-only context. Return an empty verdicts list."
    } else {
        "Closing review: verify the other reviewers' findings are fixed.\n\nEarlier reviews of this branch confirmed the findings below; the diff above is what changed since (the fixes). Give exactly one verdict with evidence for each. Vote `upheld` if the problem is still present at HEAD, `partial` if it is only partly fixed, `refuted` if it is fixed (cite the fixing code and the test that proves it) or `unverifiable`. A new finding must be in the diff above."
    };
    let preamble = read(root, "gates/review/preamble.md")?;
    let angle = read(root, "gates/review/personas/correctness.md")?;
    fit(subject, |text| {
        format!(
            "{preamble}\n\n## Your angle\n\n{angle}\n\n{text}\n## Round 1: {task} {new}\n\n{listing}## Your answer\n\nEnd your reply with exactly one JSON object between the markers:\n\n{BEGIN}\n{{\"verdicts\": [{{\"id\": \"<finding id>\", \"verdict\": \"<upheld|partial|refuted|unverifiable>\", \"evidence\": \"<file:line and why>\"}}, <one per finding>], \"findings\": [<new major or critical findings, if allowed>]}}\n{END}\n"
        )
    })
}
