//! `make roadmap` (docs/planning.md#roadmap): the roadmap read from the issue
//! tree, not from git. One line per Goal with its measure and story counts by
//! status, then its open stories, most advanced first, and its Experiments
//! marked `[experiment]`. It reads the tree once (the ten-minute cache) and
//! writes nothing.
use super::next::priority;
use super::tree::{self, Issue};
use std::{collections::BTreeMap, fmt::Write, path::Path};

/// Story statuses in the order they print; anything else follows.
const ORDER: [&str; 5] = ["In progress", "In review", "Todo", "Backlog", ""];

fn order(status: &str) -> usize {
    ORDER
        .iter()
        .position(|s| *s == status)
        .unwrap_or(ORDER.len())
}

fn status(issue: &Issue) -> &str {
    if issue.status.is_empty() {
        "no status"
    } else {
        &issue.status
    }
}

/// The Goal an issue hangs under, directly or through a Story.
fn under(issue: &Issue, goal: u64, issues: &[Issue]) -> bool {
    let mut at = issue.parent;
    for _ in 0..4 {
        match at {
            Some(n) if n == goal => return true,
            Some(n) => at = issues.iter().find(|i| i.number == n).and_then(|i| i.parent),
            None => return false,
        }
    }
    false
}

/// The report: goals by priority then number, their open stories, then a
/// count of the open issues outside any goal.
pub(crate) fn report(issues: &[Issue]) -> String {
    let mut goals: Vec<&Issue> = issues.iter().filter(|i| i.kind == "Goal").collect();
    goals.sort_by_key(|g| (priority(g), g.number));
    let mut out = String::new();
    for goal in &goals {
        let mut stories: Vec<&Issue> = issues
            .iter()
            .filter(|i| i.kind == "Story" && i.parent == Some(goal.number))
            .collect();
        stories.sort_by_key(|s| (order(&s.status), priority(s), s.number));
        let mut counts: BTreeMap<usize, (&str, usize)> = BTreeMap::new();
        for story in &stories {
            counts
                .entry(order(&story.status))
                .or_insert((status(story), 0))
                .1 += 1;
        }
        let counts: Vec<String> = counts.values().map(|(s, n)| format!("{n} {s}")).collect();
        let _ = writeln!(
            out,
            "## #{} {} ({})",
            goal.number,
            goal.title,
            counts.join(", ")
        );
        if let Some(metric) = goal.fields.get("Metric") {
            let _ = writeln!(out, "   measure: {metric}");
        }
        for story in stories {
            let area = story.fields.get("Area").map_or("", String::as_str);
            let (total, done) = story.children;
            let children = if total > 0 {
                format!(" [{done}/{total}]")
            } else {
                String::new()
            };
            let _ = writeln!(
                out,
                "   #{} {:<11} {}{}{}",
                story.number,
                status(story),
                story.title,
                if area.is_empty() {
                    String::new()
                } else {
                    format!(" ({area})")
                },
                children
            );
        }
        let mut experiments: Vec<&Issue> = issues
            .iter()
            .filter(|i| i.kind == "Experiment" && under(i, goal.number, issues))
            .collect();
        experiments.sort_by_key(|e| (order(&e.status), priority(e), e.number));
        for experiment in experiments {
            let _ = writeln!(
                out,
                "   #{} {:<11} [experiment] {}",
                experiment.number,
                status(experiment),
                experiment.title
            );
        }
        out.push('\n');
    }
    let placed = |i: &Issue| i.kind == "Goal" || i.parent.is_some();
    let loose = issues.iter().filter(|i| !placed(i)).count();
    let _ = writeln!(
        out,
        "{} goals, {} open issues, {loose} outside the tree (make next still ranks them)",
        goals.len(),
        issues.len()
    );
    out
}

pub(crate) fn command(root: &Path) -> Result<(), String> {
    let issues = tree::load(root, false)?;
    print!("{}", report(&issues));
    Ok(())
}
