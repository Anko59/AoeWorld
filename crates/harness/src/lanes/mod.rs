//! Lanes (docs/lanes.md): the path a change takes to `dev`, picked by the
//! harness from the diff, never from the agent's word. The rules are
//! `gates/lanes.json`, read from `origin/dev` like the review policy, so a
//! branch cannot widen its own lane. `make ci-explain` and `make ship` print
//! the lane; the merge commit carries it in its `Lane` trailer.
//!
//! The lane does not lower any review yet: every lane keeps the path floors of
//! `gates/review.json`. Lanes that check a rule instead of a model review,
//! revert and bump among them, come with their own pull requests (#1544 step 2).
use serde::Deserialize;
use std::path::Path;

pub(crate) mod bump;
pub(crate) mod quarantine;
pub(crate) mod revert;
pub(crate) mod start;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lane {
    /// `exp/` branches: never merged.
    Experiment,
    /// The exact inverse of a merged pull request while dev is red ([`revert`]).
    Revert,
    /// A dependency bump opened by a bot, manifests and lock files only.
    BotBump,
    /// Only the quarantine list of flaky tests.
    Quarantine,
    /// One plan file under `docs/plans/`.
    Plan,
    /// Documentation only, outside the instruction files and the plans.
    Docs,
    /// A dependency bump by an agent: manifests and lock files only.
    AgentBump,
    /// The harness, gates, workflows, Make, agent instructions or skills.
    Harness,
    Standard,
}

impl Lane {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Experiment => "experiment",
            Self::Revert => "revert",
            Self::BotBump => "bot-bump",
            Self::Quarantine => "quarantine",
            Self::Plan => "plan",
            Self::Docs => "docs",
            Self::AgentBump => "agent-bump",
            Self::Harness => "harness",
            Self::Standard => "standard",
        }
    }
}

/// `gates/lanes.json`.
/// Unknown keys are ignored (the file's `doc`), as in `gates/levels.json`.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Rules {
    pub(crate) version: u16,
    pub(crate) experiment_prefix: String,
    pub(crate) quarantine_files: Vec<String>,
    pub(crate) plan_prefix: String,
    pub(crate) docs_prefix: String,
    /// Only files with this ending are documentation; data files under `docs/`
    /// that code reads are not.
    pub(crate) docs_suffix: String,
    /// Files and folders (ending with `/`) under `docs/` that are rules agents follow.
    pub(crate) instruction_files: Vec<String>,
    /// File names that are agent instructions wherever they are.
    pub(crate) instruction_names: Vec<String>,
    pub(crate) harness_prefixes: Vec<String>,
    pub(crate) manifest_names: Vec<String>,
    pub(crate) bot_authors: Vec<String>,
}

impl Rules {
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let rules: Self =
            serde_json::from_str(text).map_err(|e| format!("gates/lanes.json: {e}"))?;
        if rules.version != 1 {
            return Err(format!(
                "gates/lanes.json: version {} is not 1",
                rules.version
            ));
        }
        Ok(rules)
    }

    /// The trusted copy (origin/dev's; the working tree while dev lacks it).
    pub(crate) fn load(root: &Path) -> Result<Self, String> {
        Self::parse(&crate::review::trusted(root, "gates/lanes.json")?)
    }

    fn name_of(path: &str) -> &str {
        path.rsplit('/').next().unwrap_or(path)
    }

    fn matches(prefixes: &[String], path: &str) -> bool {
        prefixes.iter().any(|p| {
            if p.ends_with('/') {
                path.starts_with(p.as_str())
            } else {
                path == p
            }
        })
    }

    fn instruction(&self, path: &str) -> bool {
        self.instruction_names
            .iter()
            .any(|n| n == Self::name_of(path))
            || Self::matches(&self.instruction_files, path)
    }

    fn harness(&self, path: &str) -> bool {
        self.instruction(path) || Self::matches(&self.harness_prefixes, path)
    }

    fn manifest(&self, path: &str) -> bool {
        self.manifest_names.iter().any(|n| n == Self::name_of(path))
    }

    fn plan(&self, path: &str) -> bool {
        path.strip_prefix(self.plan_prefix.as_str())
            .is_some_and(|rest| !rest.contains('/') && rest.ends_with(".md"))
    }

    fn docs(&self, path: &str) -> bool {
        path.starts_with(self.docs_prefix.as_str())
            && path.ends_with(self.docs_suffix.as_str())
            && !path.starts_with(self.plan_prefix.as_str())
            && !self.instruction(path)
    }
}

/// What the lane is picked from.
#[derive(Clone, Debug, Default)]
pub(crate) struct Change<'a> {
    pub(crate) branch: &'a str,
    /// The pull request's author, when the change has one (`make review-pr`).
    pub(crate) author: Option<&'a str>,
    /// Every path the change adds, edits or deletes against its merge base.
    pub(crate) paths: &'a [String],
}

/// The lane and the rule that picked it, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Decision {
    pub(crate) lane: Lane,
    pub(crate) reason: String,
}

impl Decision {
    /// The line `make ship` and `make ci-explain` print.
    pub(crate) fn line(&self) -> String {
        if self.lane == Lane::Revert {
            return format!(
                "lane: revert ({}); a rule check answers the review",
                self.reason
            );
        }
        if self.lane == Lane::Quarantine {
            return format!(
                "lane: quarantine ({}); a rule check answers the review when it holds",
                self.reason
            );
        }
        format!(
            "lane: {} ({}); review keeps the path floors of gates/review.json",
            self.lane.name(),
            self.reason
        )
    }
}

fn decide(lane: Lane, reason: &str) -> Decision {
    Decision {
        lane,
        reason: reason.to_owned(),
    }
}

/// The lane of a change. The first rule that holds wins, narrowest first, so a
/// change with one file outside a narrow lane falls to a wider one. A harness,
/// gate, workflow or instruction path outranks every lane but the quarantine
/// list, whatever the branch or the author.
pub(crate) fn classify(rules: &Rules, change: &Change) -> Decision {
    let paths = change.paths;
    let all = |test: &dyn Fn(&str) -> bool| !paths.is_empty() && paths.iter().all(|p| test(p));
    if all(&|p| Rules::matches(&rules.quarantine_files, p)) {
        return decide(Lane::Quarantine, "only the quarantine list of flaky tests");
    }
    if let Some(path) = paths.iter().find(|p| rules.harness(p)) {
        return Decision {
            lane: Lane::Harness,
            reason: format!("touches {path}, a harness, gate, workflow or instruction path"),
        };
    }
    if change.branch.starts_with(rules.experiment_prefix.as_str()) {
        return decide(Lane::Experiment, "an experiment branch, never merged");
    }
    let bot = change
        .author
        .is_some_and(|a| rules.bot_authors.iter().any(|b| b == a));
    if bot && all(&|p| rules.manifest(p)) {
        return decide(
            Lane::BotBump,
            "a bot's bump of manifests and lock files only",
        );
    }
    if paths.len() == 1 && rules.plan(&paths[0]) {
        return decide(Lane::Plan, "one plan file under docs/plans/");
    }
    if all(&|p| rules.docs(p)) {
        return decide(
            Lane::Docs,
            "only Markdown under docs/, outside the instruction files and the plans",
        );
    }
    if all(&|p| rules.manifest(p)) {
        return decide(Lane::AgentBump, "manifests and lock files only");
    }
    decide(Lane::Standard, "no narrower lane holds")
}

/// The line `make ci-explain` prints: the lane of `paths`, or why none was decided.
pub(crate) fn line(rules: Result<Rules, String>, branch: &str, paths: &[String]) -> String {
    match rules {
        Ok(rules) => classify(
            &rules,
            &Change {
                branch,
                author: None,
                paths,
            },
        )
        .line(),
        Err(error) => format!("lane: not decided ({error})"),
    }
}

/// The contributor `make ship` records, with the harness's lane; a lane that
/// could not be decided leaves the contributor's (`standard`).
pub(crate) fn with_lane(
    contributor: Option<&crate::ship::Contributor>,
    lane: &Result<Decision, String>,
) -> Option<crate::ship::Contributor> {
    contributor.map(|c| {
        let mut c = c.clone();
        if let Ok(decision) = lane {
            decision.lane.name().clone_into(&mut c.lane);
        }
        c
    })
}

/// The lane of the commits from `merge_base` to `head` on `branch`, with the
/// rules of `origin/dev`.
pub(crate) fn of_commit(
    root: &Path,
    branch: &str,
    merge_base: &str,
    head: &str,
) -> Result<Decision, String> {
    let rules = Rules::load(root)?;
    let paths =
        crate::ship::git::changed_between(root, merge_base, head).map_err(|e| e.to_string())?;
    Ok(classify(
        &rules,
        &Change {
            branch,
            author: None,
            paths: &paths,
        },
    ))
}

/// The lane `make ship` takes after the gates: the revert lane's rule check
/// when the branch is `revert/N` and it holds, else the lane of the diff, whose
/// quarantine rule check runs when the diff is the quarantine list alone. The
/// contributor carries the lane into the merge commit's `Lane` trailer.
pub(crate) struct ShipLane {
    /// The summary of the rule check that answers the review, when one holds.
    pub(crate) rule: Option<String>,
    pub(crate) contributor: Option<crate::ship::Contributor>,
}

pub(crate) fn for_ship(
    root: &Path,
    evidence: &crate::ship::evidence::Evidence,
    contributor: Option<&crate::ship::Contributor>,
) -> ShipLane {
    let api = start::api(root);
    let of_diff = || of_commit(root, &evidence.branch, &evidence.merge_base, &evidence.head);
    let checked = revert::number(&evidence.branch).map(|_| {
        let repository = crate::ship::git::origin_repository(root).map_err(|e| e.to_string())?;
        revert::check(
            root,
            &api,
            &repository,
            &evidence.branch,
            &evidence.merge_base,
            &evidence.head,
        )
    });
    let (lane, mut rule) = match checked {
        Some(Ok(checked)) => (
            Ok(Decision {
                lane: Lane::Revert,
                reason: checked.clone(),
            }),
            Some(format!(
                "Revert lane rule check, no model review: {checked}"
            )),
        ),
        Some(Err(reason)) => {
            eprintln!("ship: not the revert lane: {reason}; the change gets the normal review");
            (of_diff(), None)
        }
        None => (of_diff(), None),
    };
    if matches!(&lane, Ok(d) if d.lane == Lane::Quarantine) {
        match quarantine::check(root, &api, &evidence.merge_base) {
            Ok(checked) => {
                rule = Some(format!(
                    "Quarantine lane rule check, no model review: {checked}"
                ))
            }
            Err(reason) => eprintln!(
                "ship: the quarantine rule does not hold: {reason}; the change gets the normal review"
            ),
        }
    }
    match &lane {
        Ok(decision) => eprintln!("ship: {}", decision.line()),
        Err(error) => eprintln!("ship: lane not decided ({error}); the trailer says standard"),
    }
    ShipLane {
        rule,
        contributor: with_lane(contributor, &lane),
    }
}

/// `make bump-sweep` (docs/lanes.md#bot-bump): the rules of `origin/dev` and
/// `gh` with the selected account.
pub(crate) fn sweep(root: &Path) -> Result<(), String> {
    let rules = Rules::load(root)?;
    let repository = crate::ship::git::origin_repository(root).map_err(|e| e.to_string())?;
    let gh = |args: &[&str]| -> Result<serde_json::Value, String> {
        let text = crate::ship::gh(root, args).map_err(|e| e.to_string())?;
        // `pr comment` and `pr merge` print text, not JSON.
        Ok(serde_json::from_str(&text).unwrap_or(serde_json::Value::Null))
    };
    bump::sweep(&rules, &repository, &gh)
}
