//! The static checks of every merge to `dev` (`dev-checks.yml`), told in the tracking issue of
//! [`super::dev_ci`]. No later merge cancels these runs, so the first red one after a green one
//! names the merge that broke `dev`.
use super::{
    Result, Target,
    dev_ci::{Run, Runs, failed_jobs, plain, run_line},
    triage,
};
use std::path::Path;

/// Runs read from GitHub, newest first: more than a day of merges.
const RUNS_PER_PAGE: u32 = 100;
const MARKER: &str = "<!-- aoe-dev-checks: ";

#[derive(Debug, PartialEq)]
pub(super) enum Checks<'a> {
    /// No merge has a result yet.
    Unknown,
    Green(&'a Run),
    Red {
        latest: &'a Run,
        /// The oldest red run with no green one since.
        first: &'a Run,
        green: Option<&'a Run>,
        /// Runs between `green` and `first` without a result.
        silent: usize,
    },
}

/// `Some(true)` for a run that failed, `None` for one that says nothing (cancelled or not over).
fn red(run: &Run) -> Option<bool> {
    match run.conclusion.as_deref() {
        Some("success") => Some(false),
        Some("failure" | "timed_out" | "startup_failure") => Some(true),
        _ => None,
    }
}

/// What `runs`, in any order, say.
pub(super) fn checks(runs: &[Run]) -> Checks<'_> {
    let mut ordered: Vec<&Run> = runs.iter().collect();
    ordered.sort_by_key(|run| std::cmp::Reverse(run.run_number));
    let mut decided = ordered.iter().copied().filter(|run| red(run).is_some());
    let Some(latest) = decided.next() else {
        return Checks::Unknown;
    };
    if red(latest) == Some(false) {
        return Checks::Green(latest);
    }
    let (mut first, mut green) = (latest, None);
    for run in decided {
        if red(run) == Some(false) {
            green = Some(run);
            break;
        }
        first = run;
    }
    let silent = green.map_or(0, |green: &Run| {
        let between = green.run_number + 1..first.run_number;
        ordered
            .iter()
            .filter(|run| between.contains(&run.run_number))
            .count()
    });
    Checks::Red {
        latest,
        first,
        green,
        silent,
    }
}

impl Checks<'_> {
    pub(super) fn is_red(&self) -> bool {
        matches!(self, Self::Red { .. })
    }

    /// What the issue remembers of this state. Every merge has a green run: they are one state.
    fn state(&self) -> String {
        match self {
            Self::Unknown => "none".to_owned(),
            Self::Green(_) => "green".to_owned(),
            Self::Red { latest, first, .. } => format!("{} {} red", latest.id, first.id),
        }
    }

    /// Whether `body` already tells this state.
    pub(super) fn told_by(&self, body: &str) -> bool {
        body.contains(&format!("{MARKER}{} -->", self.state()))
    }

    /// The part of the issue about the static checks.
    pub(super) fn section(&self, root: &Path, target: &Target) -> Result<String> {
        let (text, complete) = match self {
            Self::Unknown => (
                "Static checks of each merge: no result yet.\n".to_owned(),
                true,
            ),
            Self::Green(run) => (
                format!(
                    "Static checks of each merge: green, last written for {}\n",
                    run_line(run)
                ),
                true,
            ),
            Self::Red { latest, .. } => {
                let (failed, complete) = failed_jobs(root, target, latest)?;
                (self.red_text(&failed), complete)
            }
        };
        // Without the failed job the state is not recorded as told: the next job writes it again.
        let marker = if complete {
            format!("\n{MARKER}{} -->\n", self.state())
        } else {
            String::new()
        };
        Ok(format!("{text}{marker}\n"))
    }

    fn red_text(&self, failed: &str) -> String {
        let Self::Red {
            latest,
            first,
            green,
            silent,
        } = self
        else {
            return String::new();
        };
        let mut text = format!(
            "### The static checks of dev are red\n\nRed since the merge **{}**: {}\n",
            plain(&first.display_title, 200),
            run_line(first)
        );
        match green {
            Some(green) => text.push_str(&format!("Last green merge: {}\n", run_line(green))),
            None => text
                .push_str("No green merge among the runs read: an older merge may be the cause.\n"),
        }
        if *silent > 0 {
            text.push_str(&format!(
                "{silent} merge(s) between the two have no result: one of them may be the cause.\n"
            ));
        }
        text.push_str(&format!(
            "\nFailed in the latest run, {}:\n{failed}",
            run_line(latest)
        ));
        text
    }
}

pub(super) fn fetch(root: &Path, target: &Target) -> Result<Vec<Run>> {
    let endpoint = format!(
        "actions/workflows/dev-checks.yml/runs?branch=dev&event=push&per_page={RUNS_PER_PAGE}"
    );
    let runs: Runs = serde_json::from_str(&triage::api(root, target, &endpoint)?)?;
    Ok(runs.workflow_runs)
}

#[cfg(test)]
#[path = "tests/dev_checks.rs"]
mod tests;
