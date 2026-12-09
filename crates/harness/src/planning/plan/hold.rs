//! Tasks wait for their Story's plan (docs/plans/README.md): under an M or L
//! Story they are ready once the reviewers passed the plan (`plan-passed`),
//! and never while the owner's veto (`plan-vetoed`) stands.
use crate::planning::tree::Issue;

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
        format!("#{number} is a big Story and its plan has not passed: make plan STORY={number}, then make plan-review")
    })
}
