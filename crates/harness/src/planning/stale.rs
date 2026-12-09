//! The staleness check of `make take` and `make duel` (docs/planning.md#take): before work on
//! issue N starts, one GraphQL request reads the merged pull requests that reference N (and
//! its parent Story when N is a Task) or whose title shares two significant words with it. Any
//! found means N may be done already: the command refuses and says how to go on. No model.
use super::tree::{self, Issue};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(crate) type Result<T> = std::result::Result<T, String>;

/// Words a title shares without meaning the same work.
const STOP: [&str; 24] = [
    "with", "from", "that", "this", "into", "when", "make", "have", "will", "than", "then", "them",
    "their", "only", "more", "each", "over", "also", "after", "before", "where", "which", "does",
    "been",
];
/// The most words one search ORs (GitHub allows five operators).
const WORDS: usize = 5;

/// A merged pull request that may have done the work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Merged {
    pub(crate) number: u64,
    pub(crate) title: String,
    pub(crate) merged_at: String,
    /// The issue it concerns.
    pub(crate) about: u64,
}

/// The distinct significant words of a title: lowercase, four letters or more, no stopword.
pub(crate) fn words(title: &str) -> BTreeSet<String> {
    title
        .split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|w| w.chars().count() >= 4 && !STOP.contains(&w.as_str()))
        .collect()
}

/// The search for merged pull requests since `created` that share a word with `title`, or none
/// when the title has fewer than two significant words.
fn search_for(repository: (&str, &str), title: &str, created: &str) -> Option<String> {
    let all = words(title);
    if all.len() < 2 {
        return None;
    }
    let mut by_length: Vec<&String> = all.iter().collect();
    by_length.sort_by_key(|w| std::cmp::Reverse(w.len()));
    let picked: Vec<&str> = by_length.iter().take(WORDS).map(|w| w.as_str()).collect();
    let day = created.get(..10).unwrap_or("2000-01-01");
    Some(format!(
        "repo:{}/{} is:pr is:merged in:title merged:>={day} sort:updated-desc {}",
        repository.0,
        repository.1,
        picked.join(" OR ")
    ))
}

const TIMELINE: &str =
    "timelineItems(last: 100, itemTypes: [CROSS_REFERENCED_EVENT, CONNECTED_EVENT]) { nodes {
  ... on CrossReferencedEvent { source { ... on PullRequest { number title mergedAt } } }
  ... on ConnectedEvent { subject { ... on PullRequest { number title mergedAt } } }
} }";
const HITS: &str = "nodes { ... on PullRequest { number title mergedAt } }";

/// The query for the subjects (`(number, title, created)` of N, then its parent Story) and the
/// variables it takes.
fn query(repository: (&str, &str), subjects: &[(u64, &str, &str)]) -> (String, Value) {
    let mut declared = String::from("$owner: String!, $name: String!");
    let mut body = String::new();
    let mut searches = String::new();
    let mut variables = json!({"owner": repository.0, "name": repository.1});
    for (at, (number, title, created)) in subjects.iter().enumerate() {
        declared.push_str(&format!(", $n{at}: Int!"));
        variables[format!("n{at}")] = json!(number);
        body.push_str(&format!(
            "  i{at}: issue(number: $n{at}) {{ body {TIMELINE} }}\n"
        ));
        if let Some(search) = search_for(repository, title, created) {
            declared.push_str(&format!(", $q{at}: String!"));
            variables[format!("q{at}")] = json!(search);
            searches.push_str(&format!(
                "  s{at}: search(query: $q{at}, type: ISSUE, first: 40) {{ {HITS} }}\n"
            ));
        }
    }
    (
        format!(
            "query({declared}) {{\n  repository(owner: $owner, name: $name) {{\n{body}  }}\n{searches}}}"
        ),
        variables,
    )
}

fn merged(node: &Value) -> Option<(u64, String, String)> {
    let at = node.get("mergedAt")?.as_str()?;
    Some((
        node.get("number")?.as_u64()?,
        node.get("title")?.as_str()?.to_owned(),
        at.to_owned(),
    ))
}

/// What a read answers for the subjects: the merged pull requests that reference or resemble each
/// of them, and the subjects whose body says `merged in #N: check`.
pub(crate) fn found(answer: &Value, subjects: &[(u64, &str, &str)]) -> (Vec<Merged>, Vec<u64>) {
    let (mut out, mut noted) = (Vec::new(), Vec::new());
    for (at, (number, title, created)) in subjects.iter().enumerate() {
        let repository = answer.pointer("/data/repository");
        let nodes = |pointer: String| -> Vec<Value> {
            repository
                .and_then(|r| r.pointer(&pointer))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        let search = |pointer: String| -> Vec<Value> {
            answer
                .pointer(&format!("/data{pointer}"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        let mut hits: Vec<(u64, String, String)> = nodes(format!("/i{at}/timelineItems/nodes"))
            .iter()
            .filter_map(|n| merged(n.get("source").or_else(|| n.get("subject"))?))
            .collect();
        let mine = words(title);
        hits.extend(
            search(format!("/s{at}/nodes"))
                .iter()
                .filter_map(merged)
                .filter(|(_, t, _)| words(t).intersection(&mine).count() >= 2),
        );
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
    let mut subjects = vec![(number, issue.title.as_str(), issue.created.as_str())];
    let story = issue
        .parent
        .filter(|_| issue.kind == "Task")
        .and_then(|p| issues.iter().find(|i| i.number == p && i.kind == "Story"));
    if let Some(story) = story {
        subjects.push((story.number, story.title.as_str(), story.created.as_str()));
    }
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
