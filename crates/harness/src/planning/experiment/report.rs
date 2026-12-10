//! `make report ISSUE=N REPORT=<file> DECISION=adopt|reject|inconclusive` (docs/planning.md#experiments):
//! checks the report, tags the branch `exp/N`, comments the report on the Experiment with the
//! decision first, closes it and files what the decision asks: a Task or Story to adopt, a
//! follow-up Experiment when inconclusive.
use crate::planning::plan::{
    check::section,
    gh::{self, Gh},
    story::{self, Story},
};
use serde_json::Value;
use std::path::Path;

pub(crate) type Result<T> = std::result::Result<T, String>;

/// The sections every report has.
pub(crate) const SECTIONS: [&str; 5] = ["Question", "Result", "Commit", "Evidence", "Decision"];
/// Marks the report's comment so a second run does not post it again.
pub(crate) const MARKER: &str = "<!-- aoe-experiment-report -->";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Adopt,
    Reject,
    Inconclusive,
}

impl Decision {
    pub(crate) fn parse(word: &str) -> Result<Self> {
        match word.trim() {
            "adopt" => Ok(Self::Adopt),
            "reject" => Ok(Self::Reject),
            "inconclusive" => Ok(Self::Inconclusive),
            other => Err(format!(
                "DECISION={other}: use adopt, reject or inconclusive"
            )),
        }
    }

    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Adopt => "adopt",
            Self::Reject => "reject",
            Self::Inconclusive => "inconclusive",
        }
    }
}

/// What is wrong with a report: a missing or empty section, no number in Result, a Commit that is
/// not `head`, a Decision section that does not begin with the decision.
pub(crate) fn problems(text: &str, decision: Decision, head: &str) -> Vec<String> {
    let mut out = Vec::new();
    for name in SECTIONS {
        match section(text, name) {
            None => out.push(format!("the section `## {name}` is missing")),
            Some(body) if body.is_empty() => out.push(format!("the section `## {name}` is empty")),
            Some(_) => {}
        }
    }
    if section(text, "Result").is_some_and(|r| !r.chars().any(|c| c.is_ascii_digit())) {
        out.push("`## Result` holds no number: give the numbers before and after".to_owned());
    }
    if section(text, "Commit").is_some_and(|c| {
        !c.split(|ch: char| !ch.is_ascii_hexdigit())
            .any(|t| t.len() >= 7 && head.starts_with(&t.to_ascii_lowercase()))
    }) {
        out.push(format!(
            "`## Commit` must name the branch head {} (the tag exp/N goes on it)",
            head.get(..12).unwrap_or(head)
        ));
    }
    if let Some(body) = section(text, "Decision") {
        let first: String = body
            .trim_start_matches(|c: char| !c.is_alphanumeric())
            .chars()
            .take_while(|c| c.is_alphanumeric())
            .collect();
        if !body.is_empty() && first.to_ascii_lowercase() != decision.word() {
            out.push(format!(
                "`## Decision` must begin with the decision, `{}`",
                decision.word()
            ));
        }
    }
    out
}

/// Everything [`publish`] needs, already read.
pub(crate) struct Input<'a> {
    pub(crate) experiment: &'a Story,
    pub(crate) report: &'a str,
    pub(crate) decision: Decision,
    /// `Story` or `Task`: what an adopted experiment becomes.
    pub(crate) adopt_as: &'a str,
    pub(crate) head: &'a str,
    pub(crate) tag_url: &'a str,
    /// Where the filed issue hangs ([`parent_of`]).
    pub(crate) parent: Option<u64>,
}

/// Where the issue a decision files hangs: an adopted Task and a follow-up Experiment beside the
/// Experiment (under its parent), an adopted Story under a Goal (the parent, or the parent's
/// Goal when the parent is a Story). Known before the tag is pushed, so a wrong place stops
/// `make report` before anything is published.
pub(crate) fn parent_of(
    decision: Decision,
    adopt_as: &str,
    parent: Option<u64>,
    issues: &[crate::planning::tree::Issue],
) -> Result<Option<u64>> {
    if decision == Decision::Reject {
        return Ok(None);
    }
    let Some(parent) = parent else {
        return Err("make report: the Experiment hangs under no Story or Goal".into());
    };
    if decision == Decision::Inconclusive || adopt_as == "Task" {
        return Ok(Some(parent));
    }
    let find = |n: u64| issues.iter().find(|i| i.number == n);
    match find(parent) {
        Some(p) if p.kind == "Goal" => Ok(Some(parent)),
        Some(p) if p.kind == "Story" => match p.parent.and_then(find) {
            Some(goal) if goal.kind == "Goal" => Ok(Some(goal.number)),
            _ => Err(format!(
                "make report: an adopted Story hangs under a Goal, and the Story #{parent} has none"
            )),
        },
        _ => Err(format!(
            "make report: #{parent}, the Experiment's parent, is not an open Story or Goal of the tree"
        )),
    }
}

/// The `make issue` document filed by a decision: the adopted Task or Story, or the follow-up
/// Experiment.
pub(crate) fn document(input: &Input<'_>) -> Option<String> {
    let issue = &input.experiment.issue;
    let n = issue.number;
    let (title, kind, status, text) = match input.decision {
        Decision::Reject => return None,
        Decision::Adopt => (
            format!("Adopt: {}", issue.title),
            input.adopt_as,
            "Todo",
            format!(
                "Adopted from experiment #{n} ({}), decision adopt; the code is at the tag `exp/{n}` ({}).\n\nIt ships like any game code: a duel (`make duel`) whose implementation may start from the tagged code, planned first when it is a big Story.\n",
                issue.url, input.tag_url
            ),
        ),
        Decision::Inconclusive => (
            format!("Follow-up of experiment #{n}: {}", issue.title),
            "Experiment",
            "Backlog",
            format!(
                "The experiment #{n} ({}) was inconclusive; its code is at the tag `exp/{n}` ({}). Plan this one to settle what it left open: make plan STORY=<this issue>.\n",
                issue.url, input.tag_url
            ),
        ),
    };
    let mut doc = format!("{title}\ntype: {kind}\n");
    if let Some(parent) = input.parent {
        doc.push_str(&format!("parent: #{parent}\n"));
    }
    for (line, field) in [("area", "Area"), ("priority", "Priority")] {
        if let Some(value) = issue.fields.get(field) {
            doc.push_str(&format!("{line}: {value}\n"));
        }
    }
    doc.push_str(&format!(
        "source: agent\nstatus: {status}\n\nSource: experiment #{n}\n\n{text}"
    ));
    let result = section(input.report, "Result").unwrap_or_default();
    doc.push_str(&format!("\n## Result of experiment #{n}\n\n{result}\n"));
    Some(doc)
}

/// The report comment: the decision first.
pub(crate) fn comment(input: &Input<'_>, filed: Option<u64>) -> String {
    let n = input.experiment.issue.number;
    let what = match (input.decision, filed) {
        (Decision::Adopt, Some(m)) => format!(" (adopted as {} #{m})", input.adopt_as),
        (Decision::Inconclusive, Some(m)) => format!(" (follow-up Experiment #{m})"),
        _ => String::new(),
    };
    format!(
        "**Decision: {}**{what}\n\n{MARKER}\n{}\n\nTag: `exp/{n}` at `{}` ({})\n",
        input.decision.word(),
        input.report.trim(),
        input.head,
        input.tag_url
    )
}

/// Files the child, comments the report and closes the Experiment. A second run finds the report
/// comment and does not post it again; the filing is `make issue`'s, which finds its open twin.
pub(crate) fn publish(
    gh: Gh<'_>,
    file: &dyn Fn(&str) -> Result<Option<u64>>,
    input: &Input<'_>,
) -> Result<Vec<String>> {
    let n = input.experiment.issue.number;
    let mut said = Vec::new();
    let filed = match document(input) {
        Some(doc) => file(&doc)?,
        None => None,
    };
    let seen = gh(
        &["issue", "view", &n.to_string(), "--json", "comments"],
        None,
    )?;
    if seen.contains(MARKER) {
        said.push(format!("#{n} already has its report comment"));
    } else {
        gh::comment(gh, n, &comment(input, filed))?;
        said.push(format!("report commented on #{n}"));
    }
    let reason = if input.decision == Decision::Inconclusive {
        "not planned"
    } else {
        "completed"
    };
    gh(
        &["issue", "close", &n.to_string(), "--reason", reason],
        None,
    )?;
    said.push(format!("#{n} closed as {reason}"));
    if let Some(m) = filed {
        said.push(format!("filed #{m}"));
    }
    Ok(said)
}

/// `make report`.
pub(crate) fn command(root: &Path) -> Result<()> {
    if !crate::agents::main_session() {
        return Err("make report is the main session's: it comments, tags and closes".into());
    }
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let number = var("EXPERIMENT_ISSUE")
        .and_then(|n| n.trim().trim_start_matches('#').parse::<u64>().ok())
        .filter(|n| *n > 0)
        .ok_or("make report ISSUE=<number> REPORT=<file> DECISION=adopt|reject|inconclusive")?;
    let path = var("REPORT").ok_or("make report: REPORT=<file> is required")?;
    let decision = Decision::parse(&var("DECISION").ok_or("make report: DECISION is required")?)?;
    let adopt_as = var("DECISION_TYPE").unwrap_or_else(|| "Task".to_owned());
    if !matches!(adopt_as.as_str(), "Story" | "Task") {
        return Err(format!("DECISION_TYPE={adopt_as}: use Story or Task"));
    }
    let report = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    let git = |args: &[&str]| crate::ship::git::git(root, args);
    let branch = crate::ship::git::branch(root)?;
    if branch != format!("exp/{number}") && !branch.starts_with(&format!("exp/{number}-")) {
        return Err(format!(
            "make report: switch to the experiment's branch exp/{number}-<slug> (on {branch})"
        ));
    }
    if !git(&["status", "--porcelain"])?.is_empty() {
        return Err(
            "make report: commit the experiment's work first (the tag goes on HEAD)".into(),
        );
    }
    let head = git(&["rev-parse", "HEAD"])?;
    let wrong = problems(&report, decision, &head);
    if !wrong.is_empty() {
        return Err(format!(
            "make report: the report is not complete:\n- {}",
            wrong.join("\n- ")
        ));
    }
    let base = git(&["merge-base", "HEAD", "origin/dev"])?;
    super::guard::check_history(root, &base).map_err(|e| format!("make report: {e}"))?;
    let (owner, name) = crate::planning::repository(root)?;
    let graphql = |q: &str, v: &Value| crate::planning::graphql(root, q, v);
    let experiment = story::read(&graphql, (&owner, &name), number)?;
    if experiment.issue.kind != "Experiment" || !experiment.open {
        return Err(format!("make report: #{number} is not an open Experiment"));
    }
    let issues = crate::planning::tree::load(root, false)?;
    let parent = parent_of(
        decision,
        &adopt_as,
        experiment.goal.as_ref().map(|g| g.0),
        &issues,
    )?;
    let tag = format!("exp/{number}");
    match git(&[
        "rev-parse",
        "--verify",
        "--quiet",
        &format!("refs/tags/{tag}^{{commit}}"),
    ]) {
        Ok(at) if at != head => {
            return Err(format!(
                "make report: the tag {tag} is at {at}, not at HEAD {head}. If that report was never published (the issue is still open), remove the local tag with `git tag -d {tag}` and run make report again; a published tag is not moved"
            ));
        }
        Ok(_) => {}
        Err(_) => {
            // An annotated tag with a message: where tag.gpgSign or tag.forceSignAnnotated is
            // set, a bare `git tag` asks for a message and fails (#1792); this one is signed.
            let message = format!("Experiment #{number}: {}", decision.word());
            git(&["tag", "-a", "-m", &message, &tag, "HEAD"])?;
        }
    }
    crate::ship::git::publish::push_tag(root, &tag)
        .map_err(|e| format!("make report: pushing {tag}: {e}"))?;
    let tag_url = format!("https://github.com/{owner}/{name}/tree/{tag}");
    let input = Input {
        experiment: &experiment,
        report: &report,
        decision,
        adopt_as: &adopt_as,
        head: &head,
        tag_url: &tag_url,
        parent,
    };
    let file = |doc: &str| crate::ship::file_issue(root, doc).map_err(|e| e.to_string());
    for line in publish(&gh::real(root)?, &file, &input)? {
        println!("make report: {line}");
    }
    println!(
        "make report: decision {} for #{number}; tag {tag} pushed",
        decision.word()
    );
    Ok(())
}
