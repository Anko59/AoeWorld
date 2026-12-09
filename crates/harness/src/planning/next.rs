//! `make next` on the planning tree (docs/planning.md#next): the ready work,
//! best first. Ready is an open Task, Bug or Experiment (or an issue with no type yet)
//! that no open issue blocks, that has no `blocked` label and that nobody has
//! taken (status In progress or In review, or an assignee). Order: work under
//! a story in progress first, then the Priority field (P0 to P3; the
//! `priority:` labels stand in until an issue has the field), then the oldest.
//! A Task under a Story waits for its plan (`plan::hold`).
use super::tree::Issue;
use std::collections::BTreeMap;

/// The rank of an issue's priority: lower first. Unprioritised issues sit
/// between medium and low, as the label order always had them.
pub(crate) fn priority(issue: &Issue) -> u8 {
    if let Some(value) = issue.fields.get("Priority") {
        return match value.as_str() {
            "P0" => 0,
            "P1" => 1,
            "P2" => 2,
            "P3" => 4,
            _ => 3,
        };
    }
    let label = |name: &str| issue.labels.iter().any(|l| l == name);
    match () {
        () if label("priority:critical") => 0,
        () if label("priority:high") => 1,
        () if label("priority:medium") => 2,
        () if label("priority:low") => 4,
        () => 3,
    }
}

/// Whether `issue` is work someone can start now.
pub(crate) fn ready(issue: &Issue) -> bool {
    // The gardener's report is no work (`health::TITLE`).
    matches!(issue.kind.as_str(), "" | "Task" | "Bug" | "Experiment")
        && issue.title != super::health::TITLE
        && issue.blocked_by.is_empty()
        && !issue.labels.iter().any(|l| l == "blocked")
        && !matches!(issue.status.as_str(), "In progress" | "In review" | "Done")
        && issue.assignees.is_empty()
}

/// The command that starts `issue`: the duel of a Task, `make experiment` for an Experiment.
pub(crate) fn hint(issue: &Issue) -> String {
    if issue.kind == "Experiment" {
        format!("make experiment ISSUE={}", issue.number)
    } else {
        super::duel::hint(issue.number)
    }
}

/// The ready issues, best first.
pub(crate) fn rank(issues: &[Issue]) -> Vec<&Issue> {
    let status: BTreeMap<u64, &str> = issues
        .iter()
        .map(|i| (i.number, i.status.as_str()))
        .collect();
    let in_flight = |issue: &Issue| {
        issue
            .parent
            .and_then(|p| status.get(&p))
            .is_some_and(|s| *s == "In progress")
    };
    let mut ready: Vec<&Issue> = issues
        .iter()
        .filter(|i| ready(i) && super::plan::hold::hold(i, issues).is_none())
        .collect();
    ready.sort_by(|a, b| {
        (!in_flight(a), priority(a), a.created.as_str(), a.number).cmp(&(
            !in_flight(b),
            priority(b),
            b.created.as_str(),
            b.number,
        ))
    });
    ready
}

/// The lines `make next` prints for the best ready issue.
pub(crate) fn describe(issue: &Issue, issues: &[Issue]) -> String {
    let mut out = format!("#{} {}\n{}", issue.number, issue.title, issue.url);
    let mut parent = issue.parent;
    let mut seen = 0;
    while let Some(number) = parent {
        let Some(found) = issues.iter().find(|i| i.number == number) else {
            out.push_str(&format!("\nunder #{number}"));
            break;
        };
        out.push_str(&format!(
            "\nunder #{} {} ({})",
            found.number,
            found.title,
            if found.kind.is_empty() {
                "no type"
            } else {
                &found.kind
            }
        ));
        parent = found.parent;
        seen += 1;
        if seen > 8 {
            break;
        }
    }
    out
}
