//! Lanes (docs/lanes.md): the path a change takes to `dev`, picked by the
//! harness from the diff, never from the agent's word. The rules are
//! `gates/lanes.json`, read from `origin/dev` like the review policy, so a
//! branch cannot widen its own lane. `make ci-explain` and `make ship` print
//! the lane; the merge commit carries it in its `Lane` trailer.
//!
//! Every lane keeps the path floors of `gates/review.json`. Lanes that check a
//! rule instead of a model review (revert, bump, quarantine) answer the review
//! themselves; the small-fix and follow-up lanes read the issue the change
//! closes ([`issue`]) and review at the path floor, never above it.
use serde::Deserialize;
use std::path::Path;

pub(crate) mod bump;
pub(crate) mod issue;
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
    /// Documentation only, outside the instruction files.
    Docs,
    /// A dependency bump by an agent: manifests and lock files only.
    AgentBump,
    /// A small change closing a Bug ([`issue`]); reviewed at the path floor.
    SmallFix,
    /// A change closing an issue whose Source is `review-finding`; reviewed at the path floor.
    FollowUp,
    /// The harness, gates, workflows, Make, agent instructions or skills.
    Harness,
    Standard,
}

impl Lane {
    /// Whether the review runs at the path floor and no higher, whatever
    /// `SHIP_TIER` asked above it (docs/lanes.md#issue-lanes).
    pub(crate) fn floor_review(self) -> bool {
        matches!(self, Self::SmallFix | Self::FollowUp)
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Experiment => "experiment",
            Self::Revert => "revert",
            Self::BotBump => "bot-bump",
            Self::Quarantine => "quarantine",
            Self::Docs => "docs",
            Self::AgentBump => "agent-bump",
            Self::SmallFix => "small-fix",
            Self::FollowUp => "follow-up",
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
    pub(crate) docs_prefix: String,
    /// Only files with this ending are documentation; data files under `docs/`
    /// that code reads are not.
    pub(crate) docs_suffix: String,
    /// Files and folders (ending with `/`) under `docs/` that are rules agents follow.
    pub(crate) instruction_files: Vec<String>,
    /// File names that are agent instructions wherever they are.
    pub(crate) instruction_names: Vec<String>,
    pub(crate) harness_prefixes: Vec<String>,
    /// Folders of game code: what ships only for an issue, `SHIP_ISSUE=N` (docs/planning.md). A harness path or a manifest inside them is not game code.
    #[serde(default)]
    pub(crate) game_prefixes: Vec<String>,
    pub(crate) manifest_names: Vec<String>,
    pub(crate) bot_authors: Vec<String>,
    /// The most lines a Bug fix adds and is still a `small-fix`: the pull
    /// request levels' own limit of the lowest level (`gates/levels.json`).
    pub(crate) small_fix_max_lines: u64,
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

    pub(crate) fn harness(&self, path: &str) -> bool {
        self.instruction(path) || Self::matches(&self.harness_prefixes, path)
    }

    fn manifest(&self, path: &str) -> bool {
        self.manifest_names.iter().any(|n| n == Self::name_of(path))
    }

    fn docs(&self, path: &str) -> bool {
        path.starts_with(self.docs_prefix.as_str())
            && path.ends_with(self.docs_suffix.as_str())
            && !self.instruction(path)
    }

    /// Game code: a path under `game_prefixes` that is no harness path, manifest or Markdown
    /// (a README or a scoreboard beside the code is not code).
    pub(crate) fn product(&self, path: &str) -> bool {
        Self::matches(&self.game_prefixes, path)
            && !self.harness(path)
            && !self.manifest(path)
            && !path.ends_with(self.docs_suffix.as_str())
    }
}

/// The first path of `merge_base..head` that is game code ([`Rules::product`]), whatever the
/// lane: a game change that also touches a gate is still a game change.
pub(crate) fn product_path(
    root: &Path,
    merge_base: &str,
    head: &str,
) -> Result<Option<String>, String> {
    let rules = Rules::load(root)?;
    let paths =
        crate::ship::git::changed_between(root, merge_base, head).map_err(|e| e.to_string())?;
    Ok(paths.into_iter().find(|p| rules.product(p)))
}

/// What the lane is picked from.
#[derive(Clone, Debug, Default)]
pub(crate) struct Change<'a> {
    pub(crate) branch: &'a str,
    /// The pull request's author, when the change has one (`make review-pr`).
    pub(crate) author: Option<&'a str>,
    /// Every path the change adds, edits or deletes against its merge base.
    pub(crate) paths: &'a [String],
    /// The issue the change closes, when `make ship` knows it ([`issue`]).
    pub(crate) issue: Option<&'a issue::Facts>,
    /// The lines the change adds, when counted.
    pub(crate) lines: Option<u64>,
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
            "lane: {} ({}); review keeps the path floors of gates/review.json{}",
            self.lane.name(),
            self.reason,
            if self.lane.floor_review() {
                " and runs at the floor, never above"
            } else {
                ""
            }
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
    if all(&|p| rules.docs(p)) {
        return decide(
            Lane::Docs,
            "only Markdown under docs/, outside the instruction files",
        );
    }
    if all(&|p| rules.manifest(p)) {
        return decide(Lane::AgentBump, "manifests and lock files only");
    }
    if let Some(facts) = change.issue {
        if facts.kind == "Bug" && change.lines.is_some_and(|l| l <= rules.small_fix_max_lines) {
            return decide(
                Lane::SmallFix,
                &format!(
                    "closes a Bug and adds at most {} lines",
                    rules.small_fix_max_lines
                ),
            );
        }
        if facts.source == "review-finding" {
            return decide(
                Lane::FollowUp,
                "closes an issue whose Source is review-finding",
            );
        }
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
                paths,
                ..Change::default()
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
/// rules of `origin/dev`. When the paths give no narrower lane than `standard`
/// and the change closes `issue`, the issue's facts are read once (GitHub; a
/// failure is said and leaves `standard`) and the small-fix and follow-up
/// rules apply.
pub(crate) fn of_commit(
    root: &Path,
    branch: &str,
    merge_base: &str,
    head: &str,
    issue: Option<u64>,
) -> Result<Decision, String> {
    let rules = Rules::load(root)?;
    let paths =
        crate::ship::git::changed_between(root, merge_base, head).map_err(|e| e.to_string())?;
    let mut change = Change {
        branch,
        paths: &paths,
        ..Change::default()
    };
    let decision = classify(&rules, &change);
    let Some(number) = issue.filter(|_| decision.lane == Lane::Standard) else {
        return Ok(decision);
    };
    let facts = match issue::of_issue(root, number) {
        Ok(facts) => facts,
        Err(error) => {
            eprintln!("ship: the issue facts of #{number} are unknown ({error}); lane standard");
            return Ok(decision);
        }
    };
    change.issue = Some(&facts);
    change.lines = issue::added_lines(root, merge_base, head).ok();
    Ok(classify(&rules, &change))
}

/// The lane `make ship` takes after the gates: the revert lane's rule check
/// when the branch is `revert/N` and it holds, else the lane of the diff, whose
/// quarantine rule check runs when the diff is the quarantine list alone. The
/// contributor carries the lane into the merge commit's `Lane` trailer.
pub(crate) struct ShipLane {
    /// The summary of the rule check that answers the review, when one holds.
    pub(crate) rule: Option<String>,
    /// The lane reviews at the path floor, never above ([`Lane::floor_review`]).
    pub(crate) floor_review: bool,
    pub(crate) contributor: Option<crate::ship::Contributor>,
}

pub(crate) fn for_ship(
    root: &Path,
    evidence: &crate::ship::evidence::Evidence,
    contributor: Option<&crate::ship::Contributor>,
) -> ShipLane {
    let api = start::api(root);
    // One issue cannot qualify the rest of a batch for a cheaper review.
    let closes = contributor.and_then(|c| match c.issues.as_slice() {
        [one] => Some(*one),
        _ => None,
    });
    let of_diff = || {
        of_commit(
            root,
            &evidence.branch,
            &evidence.merge_base,
            &evidence.head,
            closes,
        )
    };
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
        floor_review: matches!(&lane, Ok(d) if d.lane.floor_review()),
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
