//! Who competes: today's Captain, the one that does nothing and every file in `captains/`.
use super::{controls::Idle, instructions::Counted};
use aoe_simulation::{CaptainMind, TodaysCaptain};
use serde::Serialize;
use std::sync::Arc;

include!(concat!(env!("OUT_DIR"), "/minds.rs"));

/// One file of `captains/`, as the build script lists it.
pub(super) struct Candidate {
    name: &'static str,
    idea: &'static str,
    source: &'static str,
    build: fn() -> Arc<dyn CaptainMind>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) enum Who {
    Today,
    Idle,
    Candidate(usize),
}

impl Who {
    pub fn name(self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Idle => "Idle",
            Self::Candidate(i) => CANDIDATES.get(i).map_or("unlisted", |c| c.name),
        }
    }

    /// The author's sentence, and the fingerprint of the file.
    pub fn about(self) -> [&'static str; 2] {
        match self {
            Self::Today => ["The Captain the game ships with", ""],
            Self::Idle => ["Gives no order and buys nobody", ""],
            Self::Candidate(i) => CANDIDATES.get(i).map_or([""; 2], |c| [c.idea, c.source]),
        }
    }

    pub fn build(self) -> Arc<dyn CaptainMind> {
        Arc::new(Counted(match self {
            Self::Today => Arc::new(TodaysCaptain),
            Self::Idle => Arc::new(Idle),
            Self::Candidate(i) => (CANDIDATES[i].build)(),
        }))
    }
}

/// Everyone, or today's mind with the named ones.
pub(super) fn chosen(names: &[String]) -> Result<Vec<Who>, String> {
    let all: Vec<_> = [Who::Today, Who::Idle]
        .into_iter()
        .chain((0..CANDIDATES.len()).map(Who::Candidate))
        .collect();
    if let Some(unknown) = names
        .iter()
        .find(|name| all.iter().all(|who| !who.name().eq_ignore_ascii_case(name)))
    {
        return Err(format!("no mind is called {unknown}"));
    }
    Ok(all
        .into_iter()
        .filter(|&who| {
            names.is_empty()
                || who == Who::Today
                || names.iter().any(|n| who.name().eq_ignore_ascii_case(n))
        })
        .collect())
}
