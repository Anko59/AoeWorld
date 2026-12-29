//! What started a CI run, as far as the job selection cares (docs/ci-selection.md, "Safety net").
//! `select` and `required` read the same environment, so both compute the same selection.
use super::{
    registry::{Cadence, Registry},
    select::eligible,
};
use std::collections::BTreeSet;

/// The event of a run, reduced to what changes the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Trigger {
    /// A pull request into any branch but `main`, or a run started by hand on a branch: the `pr`
    /// cadence against the merge base.
    PullRequest,
    /// A push to `dev`: the `ci` cadence without the jobs that run after merge only.
    DevPush,
    /// The `ci` cadence whole: the daily run, a run started by hand on `dev` or `main`, a push to
    /// `main`, and a pull request into `main` (the release candidate), which a base narrows by paths.
    Full,
}

impl Trigger {
    /// The trigger from GitHub's variables: `base_requested` says the run compares with a base
    /// (a pull request, or a hand-started run on a branch). Outside GitHub nothing is set.
    pub(crate) fn from_env(base_requested: bool, get: impl Fn(&str) -> Option<String>) -> Self {
        let named = |name: &str, value: &str| get(name).is_some_and(|found| found == value);
        if named("GITHUB_EVENT_NAME", "push") && named("GITHUB_REF_NAME", "dev") {
            Self::DevPush
        } else if base_requested && !named("GITHUB_BASE_REF", "main") {
            Self::PullRequest
        } else {
            Self::Full
        }
    }

    pub(crate) fn current(base_requested: bool) -> Self {
        Self::from_env(base_requested, |name| std::env::var(name).ok())
    }

    pub(crate) fn cadence(self) -> Cadence {
        match self {
            Self::PullRequest => Cadence::Pr,
            Self::DevPush | Self::Full => Cadence::Ci,
        }
    }

    /// The jobs this trigger can run.
    pub(crate) fn eligible(self, registry: &Registry) -> BTreeSet<String> {
        let mut jobs = eligible(registry, self.cadence());
        if self == Self::PullRequest {
            for job in ["target-performance", "game-score", "fuzz-smoke"] {
                jobs.remove(job);
            }
        } else if self == Self::DevPush {
            for job in after_merge_jobs(registry) {
                jobs.remove(&job);
            }
        }
        jobs
    }
}

/// The jobs only the `ci` cadence runs: no pull request into `dev` and no push to `dev` runs them
/// (`native-coverage`, `qualification`, `exhaustive`).
pub(crate) fn after_merge_jobs(registry: &Registry) -> BTreeSet<String> {
    let on_pull_requests = eligible(registry, Cadence::Pr);
    eligible(registry, Cadence::Ci)
        .into_iter()
        .filter(|job| !on_pull_requests.contains(job))
        .collect()
}
