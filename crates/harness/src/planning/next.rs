//! `make next` on the planning tree (docs/planning.md#next): the ready work,
//! best first. Ready is an open Task, Bug or Experiment (or an issue with no type yet)
//! that no open issue blocks, that has no `blocked` label and that nobody has
//! taken (status In progress or In review, or an assignee). When dev is red, flaky reports come first.
//! Then work under a story in progress, then the Priority field (P0 to P3; the
//! `priority:` labels stand in until an issue has the field), then the oldest.
//! A Task under a Story waits for its plan (`plan::hold`).
use super::tree::Issue;
use std::collections::BTreeMap;

/// Shared with the status and triage writers. The planning query already reads titles.
pub(crate) const AGENT_LABEL: &str = "agent-found";
pub(crate) const DEV_RED: &str = "CI on dev: red";
pub(crate) const FLAKY_PREFIX: &str = "Flaky e2e test: ";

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

/// The command that starts `issue`: `make take` (then a branch, focused tests and `make ship`),
/// `make experiment` for an Experiment.
pub(crate) fn hint(issue: &Issue) -> String {
    let kind = if issue.kind == "Experiment" {
        "experiment"
    } else {
        "take"
    };
    format!("make {kind} ISSUE={}", issue.number)
}

/// The ready issues, best first.
pub(crate) fn rank(issues: &[Issue], tracking: u64) -> Vec<&Issue> {
    let red = issues
        .iter()
        .any(|i| i.number == tracking && i.title == DEV_RED);
    let status: BTreeMap<u64, &str> = issues
        .iter()
        .map(|i| (i.number, i.status.as_str()))
        .collect();
    let mut ready: Vec<_> = issues
        .iter()
        .filter(|i| {
            i.number != tracking && ready(i) && super::plan::hold::hold(i, issues).is_none()
        })
        .collect();
    ready.sort_by_key(|i| {
        let flaky = red
            && i.kind == "Bug"
            && i.title.starts_with(FLAKY_PREFIX)
            && i.labels.iter().any(|label| label == AGENT_LABEL);
        let active = i.parent.and_then(|p| status.get(&p)) == Some(&"In progress");
        (!flaky, !active, priority(i), i.created.as_str(), i.number)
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

/// Print the best ready issue (`make next`), skipping the tracking issue `tracking` and any
/// candidate the staleness check finds shipped work for (each named; at most five checked).
pub(crate) fn hand_out(
    root: &std::path::Path,
    issues: &[Issue],
    tracking: u64,
) -> std::result::Result<(), String> {
    // Never a tracking issue edited in place (`dev_ci`), and never one the staleness check
    // finds work already shipped for: those are named and skipped (at most five checked).
    let (owner, name) = super::repository(root)?;
    let graphql =
        |query: &str, variables: &serde_json::Value| super::graphql(root, query, variables);
    let (mut handed, mut skipped) = (false, 0);
    for issue in rank(issues, tracking).into_iter().take(5) {
        match super::stale::findings(&graphql, issues, (&owner, &name), issue.number) {
            Ok(Some(done)) => {
                println!("skipped:\n{done}\n");
                skipped += 1;
                continue;
            }
            Ok(None) => {}
            Err(error) => eprintln!("staleness check of #{} skipped: {error}", issue.number),
        }
        println!("{}\nstart: {}", describe(issue, issues), hint(issue));
        handed = true;
        break;
    }
    if !handed && skipped == 0 {
        println!("no open issue is ready");
    } else if !handed {
        println!(
            "no open issue to hand out: the best ready ones above have shipped work; close them \
             or take one with STILL_NEEDED='<what is left>'"
        );
    }
    Ok(())
}
