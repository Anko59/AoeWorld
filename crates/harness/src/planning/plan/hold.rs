//! Tasks wait for their Story's plan (docs/plans/README.md): under an M or L
//! Story they are ready once the reviewers passed the plan (`plan-passed`),
//! and never while the owner's veto (`plan-vetoed`) stands. The label counts
//! only for the plan text the latest verdict reviewed ([`verify`]).
use super::body;
use crate::planning::tree::Issue;
use serde_json::{Value, json};

pub(crate) const PASSED: &str = "plan-passed";
pub(crate) const VETOED: &str = "plan-vetoed";

fn has(issue: &Issue, label: &str) -> bool {
    issue.labels.iter().any(|l| l == label)
}

/// Whether the Story needs a plan: its Size is M or L.
pub(crate) fn needs_plan(story: &Issue) -> bool {
    matches!(
        story.fields.get("Size").map(String::as_str),
        Some("M" | "L")
    )
}

/// Why `issue` may not start because of its Story's plan, if it may not.
pub(crate) fn hold(issue: &Issue, issues: &[Issue]) -> Option<String> {
    // An Experiment's own plan (one reviewer) holds it when it is M or L.
    if issue.kind == "Experiment" {
        let number = issue.number;
        if has(issue, VETOED) {
            return Some(format!(
                "the owner vetoed the plan of #{number} (label {VETOED})"
            ));
        }
        if needs_plan(issue) && !has(issue, PASSED) {
            return Some(format!(
                "#{number} is a big Experiment and its plan has not passed (or was edited after its pass): make plan STORY={number} if it has none, then make plan-review STORY={number}"
            ));
        }
    }
    let story = issues
        .iter()
        .find(|i| Some(i.number) == issue.parent && i.kind == "Story")?;
    let number = story.number;
    if has(story, VETOED) {
        return Some(format!(
            "the owner vetoed the plan of #{number} (label {VETOED})"
        ));
    }
    (needs_plan(story) && !has(story, PASSED)).then(|| {
        format!("#{number} is a big Story and its plan has not passed (or was edited after its pass): make plan STORY={number} if it has none, then make plan-review STORY={number}")
    })
}

const MARK: &str = "<!-- aoe-plan-review: ";

/// The line a verdict comment ends with: the reviewed plan's hash and result.
pub(crate) fn marker(hash: &str, pass: bool) -> String {
    format!("{MARK}{hash} {} -->", if pass { "pass" } else { "fail" })
}

/// The plan hash of the latest verdict if it passed.
fn passed_hash<'a>(comments: impl DoubleEndedIterator<Item = &'a str>) -> Option<String> {
    let line = comments.rev().find_map(|c| {
        let at = c.find(MARK)? + MARK.len();
        Some(c[at..].split("-->").next()?.trim().to_owned())
    })?;
    let (hash, result) = line.split_once(' ')?;
    (result == "pass").then(|| hash.to_owned())
}

const QUERY: &str = "query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) { issue(number: $number) {
    body comments(last: 100) { nodes { body } }
  } }
}";

/// Takes `plan-passed` off every Story whose plan is not the one its latest
/// passing verdict reviewed (edited since, or no verdict found).
pub(crate) fn verify(
    issues: &mut [Issue],
    graphql: &dyn Fn(&str, &Value) -> Result<Value, String>,
    (owner, name): (&str, &str),
) -> Result<(), String> {
    for story in issues
        .iter_mut()
        .filter(|i| matches!(i.kind.as_str(), "Story" | "Experiment") && has(i, PASSED))
    {
        let answer = graphql(
            QUERY,
            &json!({"owner": owner, "name": name, "number": story.number}),
        )?;
        let node = answer.pointer("/data/repository/issue");
        let text = |p: &str| node.and_then(|n| n.pointer(p)).and_then(Value::as_str);
        let current = text("/body")
            .and_then(body::extract)
            .map(|p| body::hash(&p));
        let comments = node
            .and_then(|n| n.pointer("/comments/nodes"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|c| c.get("body")?.as_str());
        if current.is_none() || current != passed_hash(comments) {
            story.labels.retain(|l| l != PASSED);
        }
    }
    Ok(())
}
