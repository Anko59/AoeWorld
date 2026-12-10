//! The staleness check of `make take` and `make duel` (docs/planning.md#take): before work on
//! issue N starts, one GraphQL request reads the merged pull requests linked to N (and to its
//! parent Story when N is a Task) and keeps those that were shipped for it: their description
//! names it on a `Closes #N`, `Refs #N` or `Fixes #N` line, which `make ship SHIP_ISSUE=N`
//! writes. Any found means N may be done already: the command refuses and says how to go on.
//! A title that merely shares words is not a match (two false alarms in three on 12-10).
use super::tree::{self, Issue};
use serde_json::{Value, json};

pub(crate) type Result<T> = std::result::Result<T, String>;

/// A merged pull request that may have done the work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Merged {
    pub(crate) number: u64,
    pub(crate) title: String,
    pub(crate) merged_at: String,
    /// The issue it concerns.
    pub(crate) about: u64,
}

const TIMELINE: &str =
    "timelineItems(last: 100, itemTypes: [CROSS_REFERENCED_EVENT, CONNECTED_EVENT]) { nodes {
  ... on CrossReferencedEvent { source { ... on PullRequest { number title mergedAt body } } }
  ... on ConnectedEvent { subject { ... on PullRequest { number title mergedAt body } } }
} }";

/// Whether a pull request description was shipped for issue `number`: a line that is
/// `Closes #N`, `Refs #N`, `Fixes #N` or `Resolves #N` (any case), with nothing after N.
pub(crate) fn shipped_for(body: &str, number: u64) -> bool {
    let wanted = format!("#{number}");
    body.lines().any(|line| {
        let mut words = line.split_whitespace();
        let keyword = words.next().unwrap_or("").to_ascii_lowercase();
        ["closes", "refs", "fixes", "resolves"].contains(&keyword.as_str())
            && words.next() == Some(wanted.as_str())
            && words.next().is_none()
    })
}

/// The query for the subjects (`(number, title, created)` of N, then its parent Story) and the
/// variables it takes.
fn query(repository: (&str, &str), subjects: &[(u64, &str, &str)]) -> (String, Value) {
    let mut declared = String::from("$owner: String!, $name: String!");
    let mut body = String::new();
    let mut variables = json!({"owner": repository.0, "name": repository.1});
    for (at, (number, _, _)) in subjects.iter().enumerate() {
        declared.push_str(&format!(", $n{at}: Int!"));
        variables[format!("n{at}")] = json!(number);
        body.push_str(&format!(
            "  i{at}: issue(number: $n{at}) {{ body {TIMELINE} }}\n"
        ));
    }
    (
        format!(
            "query({declared}) {{\n  repository(owner: $owner, name: $name) {{\n{body}  }}\n}}"
        ),
        variables,
    )
}

fn merged(node: &Value, about: u64) -> Option<(u64, String, String)> {
    let at = node.get("mergedAt")?.as_str()?;
    if !shipped_for(node.get("body")?.as_str()?, about) {
        return None;
    }
    Some((
        node.get("number")?.as_u64()?,
        node.get("title")?.as_str()?.to_owned(),
        at.to_owned(),
    ))
}

/// What a read answers for the subjects: the merged pull requests shipped for each of them, and
/// the subjects whose body says `merged in #N: check`.
pub(crate) fn found(answer: &Value, subjects: &[(u64, &str, &str)]) -> (Vec<Merged>, Vec<u64>) {
    let (mut out, mut noted) = (Vec::new(), Vec::new());
    for (at, (number, _, created)) in subjects.iter().enumerate() {
        let repository = answer.pointer("/data/repository");
        let nodes = |pointer: String| -> Vec<Value> {
            repository
                .and_then(|r| r.pointer(&pointer))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        let hits: Vec<(u64, String, String)> = nodes(format!("/i{at}/timelineItems/nodes"))
            .iter()
            .filter_map(|n| merged(n.get("source").or_else(|| n.get("subject"))?, *number))
            .collect();
        if repository
            .and_then(|r| r.pointer(&format!("/i{at}/body")))
            .and_then(Value::as_str)
            .is_some_and(tree::merged_note)
        {
            noted.push(*number);
        }
        for (pr, title, merged_at) in hits {
            let seen = out.iter().any(|m: &Merged| m.number == pr);
            if !seen && merged_at.as_str() >= created.get(..10).unwrap_or("") {
                out.push(Merged {
                    number: pr,
                    title,
                    merged_at,
                    about: *number,
                });
            }
        }
    }
    (out, noted)
}

/// The refusal text for the findings.
pub(crate) fn refusal(number: u64, command: &str, hits: &[Merged], noted: &[u64]) -> String {
    let mut out = format!("make {command}: #{number} may already be done:\n");
    for hit in hits {
        out.push_str(&format!(
            "  #{} {} (merged {}, about #{})\n",
            hit.number,
            hit.title,
            hit.merged_at.get(..10).unwrap_or(&hit.merged_at),
            hit.about
        ));
    }
    for n in noted {
        out.push_str(&format!("  the body of #{n} says `merged in #N: check`\n"));
    }
    out.push_str(&format!(
        "Close the issue if it is done, or rerun with STILL_NEEDED='<what is left>' (the text is posted on #{number} and the command goes on)."
    ));
    out
}

/// The subjects of a check: N, and its parent Story when N is a Task.
fn subjects(issues: &[Issue], issue: &Issue) -> Vec<(u64, String, String)> {
    let mut subjects = vec![(issue.number, issue.title.clone(), issue.created.clone())];
    let story = issue
        .parent
        .filter(|_| issue.kind == "Task")
        .and_then(|p| issues.iter().find(|i| i.number == p && i.kind == "Story"));
    if let Some(story) = story {
        subjects.push((story.number, story.title.clone(), story.created.clone()));
    }
    subjects
}

/// The merged work shipped for issue `number` (and its Story), as `make next` reports it before
/// handing the issue out: `None` when nothing was shipped for it.
pub(crate) fn findings(
    graphql: &dyn Fn(&str, &Value) -> Result<Value>,
    issues: &[Issue],
    repository: (&str, &str),
    number: u64,
) -> Result<Option<String>> {
    let Some(issue) = issues.iter().find(|i| i.number == number) else {
        return Ok(None);
    };
    let owned = subjects(issues, issue);
    let subjects: Vec<(u64, &str, &str)> = owned
        .iter()
        .map(|(n, t, c)| (*n, t.as_str(), c.as_str()))
        .collect();
    let (query, variables) = query(repository, &subjects);
    let (hits, noted) = found(&graphql(&query, &variables)?, &subjects);
    Ok((!hits.is_empty() || !noted.is_empty()).then(|| refusal(number, "next", &hits, &noted)))
}

const COMMENT: &str = "mutation($subjectId: ID!, $body: String!) { addComment(input: {subjectId: $subjectId, body: $body}) { clientMutationId } }";

/// The check for issue `number` of `issues` (N, and its parent Story when N is a Task): `Ok` when
/// nothing was merged for it or `still_needed` says what is left (posted on N, once per call).
pub(crate) fn guard(
    graphql: &dyn Fn(&str, &Value) -> Result<Value>,
    issues: &[Issue],
    repository: (&str, &str),
    (number, command): (u64, &str),
    still_needed: Option<&str>,
) -> Result<()> {
    let Some(issue) = issues.iter().find(|i| i.number == number) else {
        return Ok(());
    };
    let owned = subjects(issues, issue);
    let subjects: Vec<(u64, &str, &str)> = owned
        .iter()
        .map(|(n, t, c)| (*n, t.as_str(), c.as_str()))
        .collect();
    let (query, variables) = query(repository, &subjects);
    let (hits, noted) = found(&graphql(&query, &variables)?, &subjects);
    if hits.is_empty() && noted.is_empty() {
        return Ok(());
    }
    let Some(left) = still_needed.map(str::trim).filter(|t| !t.is_empty()) else {
        return Err(refusal(number, command, &hits, &noted));
    };
    let listed: Vec<String> = hits.iter().map(|h| format!("#{}", h.number)).collect();
    let body = format!(
        "Still needed (`STILL_NEEDED` of make {command}), though merged work may overlap ({}): {left}",
        if listed.is_empty() {
            "no pull request".to_owned()
        } else {
            listed.join(", ")
        }
    );
    graphql(COMMENT, &json!({"subjectId": issue.id, "body": body}))?;
    Ok(())
}

/// [`guard`] with `gh` and `STILL_NEEDED` from the environment.
pub(crate) fn command_guard(
    root: &std::path::Path,
    issues: &[Issue],
    number: u64,
    command: &str,
) -> Result<()> {
    let (owner, name) = super::repository(root)?;
    let graphql = |query: &str, variables: &Value| super::graphql(root, query, variables);
    let still = std::env::var("STILL_NEEDED").ok();
    guard(
        &graphql,
        issues,
        (&owner, &name),
        (number, command),
        still.as_deref(),
    )
}
