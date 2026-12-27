//! A Task of a planned Story is reviewed against its plan, and the Story's
//! success measure is restated when its last Task is done (docs/plans/README.md).
use crate::planning::{
    plan::{
        check,
        gh::{self, Gh},
    },
    tree::Issue,
};
use std::path::Path;

/// The plan a Task's pull request is reviewed against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Conformance {
    pub(crate) story: u64,
    pub(crate) text: String,
}

/// The number of the Story that issue `number` hangs under.
pub(crate) fn story_of(issues: &[Issue], number: u64) -> Option<u64> {
    let parent = issues.iter().find(|i| i.number == number)?.parent?;
    issues
        .iter()
        .find(|i| i.number == parent && i.kind == "Story")
        .map(|s| s.number)
}

/// The plan in the body of Story `story`, read through `graphql`.
pub(crate) fn plan_of(root: &Path, story: u64) -> Option<String> {
    let (owner, name) = crate::planning::repository(root).ok()?;
    let graphql = |q: &str, v: &serde_json::Value| crate::planning::graphql(root, q, v);
    let story = super::story::read(&graphql, (&owner, &name), story).ok()?;
    super::body::extract(&story.body)
}

/// Load the tree once, then read each distinct Story plan once.
pub(crate) fn for_ship(root: &Path) -> Vec<Conformance> {
    let Ok(numbers) =
        crate::planning::ship_issue::numbers(&std::env::var("SHIP_ISSUE").unwrap_or_default())
    else {
        return Vec::new();
    };
    let issues = match crate::planning::tree::load(root, false) {
        Ok(issues) => issues,
        Err(error) => {
            eprintln!(
                "plan conformance: the issue tree could not be read ({error}); reviewing without the plan"
            );
            return Vec::new();
        }
    };
    let stories: std::collections::BTreeSet<_> = numbers
        .into_iter()
        .filter_map(|n| story_of(&issues, n))
        .collect();
    stories
        .into_iter()
        .filter_map(|story| {
            Some(Conformance {
                story,
                text: plan_of(root, story)?,
            })
        })
        .collect()
}

impl Conformance {
    /// What the reviewers' task gets after the pull request's description.
    pub(crate) fn section(&self) -> String {
        format!(
            "\n\n## The plan this change implements\n\nStory #{} (its issue body):\n\n{}\n",
            self.story,
            self.text.trim()
        )
    }
}

/// Adds the plan reviewer and the plan text to a review's personas and task.
pub(crate) fn apply(plans: &[Conformance], personas: &mut Vec<String>, task: &mut String) {
    if !plans.is_empty() {
        personas.push("plan-conformance".to_owned());
    }
    for plan in plans {
        task.push_str(&plan.section());
    }
}

pub(crate) const CHECKED: &str = "success-check";

/// Open Stories whose every sub-issue is done and that were not checked yet.
pub(crate) fn due(issues: &[Issue]) -> Vec<&Issue> {
    issues
        .iter()
        .filter(|i| i.kind == "Story" && i.children.0 > 0 && i.children.0 == i.children.1)
        .filter(|i| !i.labels.iter().any(|l| l == CHECKED))
        .collect()
}

/// The comment that restates the success measure.
pub(crate) fn comment(story: &Issue, measure: &str) -> String {
    format!(
        "All {} Tasks of #{} are done. The plan in its description promised this success measure; verify it before closing the Story:\n\n{}\n\nIf it holds, close the Story. If it does not, open a Task for the gap.\n",
        story.children.0,
        story.number,
        measure
            .trim()
            .lines()
            .map(|l| format!("> {l}"))
            .collect::<Vec<_>>()
            .join("\n")
    )
}

/// Comments the measure on every due Story that has a plan, and marks
/// it. Returns the Stories commented.
pub(crate) fn sweep(
    issues: &[Issue],
    plan_of: &dyn Fn(u64) -> Option<String>,
    gh: Gh<'_>,
) -> Vec<u64> {
    let mut done = Vec::new();
    for story in due(issues) {
        let Some(text) = plan_of(story.number) else {
            continue;
        };
        // The Tasks are not all filed yet: a Story with fewer sub-issues than
        // the plan lists Tasks is not done.
        let planned = check::section(&text, "Tasks").map_or(0, |t| {
            t.lines()
                .filter(|l| l.trim_start().starts_with("- ["))
                .count()
        });
        if usize::try_from(story.children.0).unwrap_or(usize::MAX) < planned {
            continue;
        }
        let Some(measure) = check::section(&text, "Success measure").filter(|m| !m.is_empty())
        else {
            continue;
        };
        // The label first, so a failed label never means a second comment; a
        // failed comment takes the label back.
        let result = gh::add_label(gh, story.number, CHECKED, "FBCA04").and_then(|()| {
            gh::comment(gh, story.number, &comment(story, &measure)).inspect_err(|_| {
                let _ = gh(
                    &[
                        "issue",
                        "edit",
                        &story.number.to_string(),
                        "--remove-label",
                        CHECKED,
                    ],
                    None,
                );
            })
        });
        match result {
            Ok(()) => done.push(story.number),
            Err(error) => eprintln!("success check of #{}: {error}", story.number),
        }
    }
    done
}

/// The sweep of `make next` and `make plan-check`, on the real GitHub.
pub(crate) fn command(root: &Path, issues: &[Issue]) -> Result<Vec<u64>, String> {
    if due(issues).is_empty() {
        return Ok(Vec::new());
    }
    let gh = gh::real(root)?;
    Ok(sweep(issues, &|story| plan_of(root, story), &gh))
}
