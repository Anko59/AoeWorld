//! `make report ISSUE=N REPORT=<file> DECISION=adopt|reject|inconclusive` (docs/planning.md#experiments):
//! checks the report, tags its commit `exp/N-<commit>`, comments it on the Experiment with the
//! decision first and, for `adopt`, files one ordinary Task that lands the result. The Experiment
//! stays open: its next idea reports there too.
use crate::planning::plan::{
    check::section,
    gh::{self, Gh},
    story::{self, Story},
};
use serde_json::Value;
use std::path::Path;

pub(crate) type Result<T> = std::result::Result<T, String>;

/// The sections every report has.
pub(crate) const SECTIONS: [&str; 3] = ["Idea", "Result", "Evidence"];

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

/// What is wrong with a report: a missing or empty section, no number in Result.
pub(crate) fn problems(text: &str) -> Vec<String> {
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
    out
}

/// Everything [`publish`] needs, already read.
pub(crate) struct Input<'a> {
    pub(crate) experiment: &'a Story,
    pub(crate) report: &'a str,
    pub(crate) decision: Decision,
    pub(crate) head: &'a str,
    pub(crate) tag: &'a str,
    pub(crate) tag_url: &'a str,
}

/// The `make issue` document of the Task that lands an adopted result, beside the Experiment.
pub(crate) fn document(input: &Input<'_>) -> Result<Option<String>> {
    if input.decision != Decision::Adopt {
        return Ok(None);
    }
    let issue = &input.experiment.issue;
    let n = issue.number;
    let (parent, _) = input
        .experiment
        .goal
        .as_ref()
        .ok_or("make report: the Experiment hangs under no Story or Goal")?;
    let idea = section(input.report, "Idea").unwrap_or_default();
    let title: String = idea
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(100)
        .collect();
    let mut doc = format!("Land: {}\ntype: Task\nparent: #{parent}\n", title.trim());
    for (line, field) in [("area", "Area"), ("priority", "Priority")] {
        if let Some(value) = issue.fields.get(field) {
            doc.push_str(&format!("{line}: {value}\n"));
        }
    }
    doc.push_str(&format!(
        "source: agent\nstatus: Todo\n\nSource: experiment #{n}\n\nThe experiment #{n} proved this; its code is at the tag `{}` ({}). Land it as an ordinary task with the normal rigour: clean code, focused tests, the same numbers measured again, `make ship`.\n\n{}\n",
        input.tag, input.tag_url, input.report.trim()
    ));
    Ok(Some(doc))
}

/// The hidden line that says this very report is posted, so a second run does not post it again;
/// another report or decision at the same commit is another report.
fn marker(input: &Input<'_>) -> String {
    let said = format!(
        "{}\n{}\n{}",
        input.tag,
        input.decision.word(),
        input.report.trim()
    );
    let hash = blake3::hash(said.as_bytes()).to_hex();
    format!("<!-- aoe-experiment-report {} -->", &hash[..16])
}

/// The report comment: the decision first.
pub(crate) fn comment(input: &Input<'_>, filed: Option<u64>) -> String {
    let landed = filed.map_or(String::new(), |m| format!(" (lands with #{m})"));
    format!(
        "**Decision: {}**{landed}\n\n{}\n{}\n\nTag: `{}` at `{}` ({})\n",
        input.decision.word(),
        marker(input),
        input.report.trim(),
        input.tag,
        input.head,
        input.tag_url
    )
}

/// Files the Task of an adopted result and comments the report. A second run posts nothing again:
/// the filing is `make issue`'s, which finds its open twin.
pub(crate) fn publish(
    gh: Gh<'_>,
    file: &dyn Fn(&str) -> Result<Option<u64>>,
    input: &Input<'_>,
) -> Result<Vec<String>> {
    let n = input.experiment.issue.number;
    let mut said = Vec::new();
    let filed = match document(input)? {
        Some(doc) => file(&doc)?,
        None => None,
    };
    let seen = gh(
        &["issue", "view", &n.to_string(), "--json", "comments"],
        None,
    )?;
    if seen.contains(&marker(input)) {
        said.push(format!("#{n} already has this report"));
    } else {
        gh::comment(gh, n, &comment(input, filed))?;
        said.push(format!("report commented on #{n}, which stays open"));
    }
    if let Some(m) = filed {
        said.push(format!("filed #{m}"));
    }
    Ok(said)
}

/// `make report`.
pub(crate) fn command(root: &Path) -> Result<()> {
    if !crate::agents::main_session() {
        return Err("make report is the main session's: it comments, tags and files".into());
    }
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let number = var("EXPERIMENT_ISSUE")
        .and_then(|n| n.trim().trim_start_matches('#').parse::<u64>().ok())
        .filter(|n| *n > 0)
        .ok_or("make report ISSUE=<number> REPORT=<file> DECISION=adopt|reject|inconclusive")?;
    let path = var("REPORT").ok_or("make report: REPORT=<file> is required")?;
    let decision = Decision::parse(&var("DECISION").ok_or("make report: DECISION is required")?)?;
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
    let wrong = problems(&report);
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
    let tag = format!("exp/{number}-{}", &head[..12]);
    let tag_url = format!("https://github.com/{owner}/{name}/tree/{tag}");
    let input = Input {
        experiment: &experiment,
        report: &report,
        decision,
        head: &head,
        tag: &tag,
        tag_url: &tag_url,
    };
    // Built before the tag is pushed, so a report that cannot be filed publishes nothing.
    document(&input)?;
    if git(&[
        "rev-parse",
        "--verify",
        "--quiet",
        &format!("refs/tags/{tag}"),
    ])
    .is_err()
    {
        // An annotated tag with a message: where tag.gpgSign or tag.forceSignAnnotated is
        // set, a bare `git tag` asks for a message and fails (#1792); this one is signed.
        let message = format!("Experiment #{number}: {}", decision.word());
        git(&["tag", "-a", "-m", &message, &tag, "HEAD"])?;
    }
    crate::ship::git::publish::push_tag(root, &tag, &head)
        .map_err(|e| format!("make report: pushing {tag}: {e}"))?;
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
