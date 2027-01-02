//! Who competes in a league: today's mind, the one that does nothing and every entered file.
use super::{controls::Idle, instructions::Counted};
use aoe_simulation::{CaptainMind, GeneralMind, TodaysCaptain, TodaysGeneral};
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::Arc};

include!(concat!(env!("OUT_DIR"), "/minds.rs"));

/// Captains against Captains, or Generals who all lead the same Captains.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum League {
    #[default]
    Captains,
    Generals,
}

impl League {
    /// Where its results go.
    pub fn out(self) -> &'static Path {
        Path::new(match self {
            Self::Captains => ".cache/captains",
            Self::Generals => ".cache/captains/generals",
        })
    }

    /// Draws of chance on each piece of land.
    pub fn draws(self) -> u64 {
        match self {
            Self::Captains => 3,
            // A campaign is long and has chance enough in it.
            Self::Generals => 1,
        }
    }

    /// Fingerprint of all that decides its fights.
    pub fn rules(self) -> &'static str {
        match self {
            Self::Captains => env!("CONTEST_RULES_CAPTAINS"),
            Self::Generals => env!("CONTEST_RULES_GENERALS"),
        }
    }
}

// With no file entered nobody builds one.
#[allow(dead_code)]
enum Build {
    Captain(fn() -> Arc<dyn CaptainMind>),
    General(fn() -> Arc<dyn GeneralMind>),
}

/// One entered file, as the build script lists it.
struct Candidate {
    name: &'static str,
    idea: &'static str,
    source: &'static str,
    build: Build,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) enum Who {
    #[default]
    Today,
    Idle,
    Candidate(usize),
    /// Panics in the middle of a game.
    #[cfg(test)]
    Broken,
    /// Ends its process in the middle of a game.
    #[cfg(test)]
    Deadly(super::tests::watch::Deadly),
}

impl Who {
    pub fn name(self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Idle => "Idle",
            Self::Candidate(i) => CANDIDATES.get(i).map_or("unlisted", |c| c.name),
            #[cfg(test)]
            Self::Broken => "Broken",
            #[cfg(test)]
            Self::Deadly(_) => "Deadly",
        }
    }

    /// The author's sentence, and the fingerprint of the file.
    pub(super) fn about(self, league: League) -> [&'static str; 2] {
        match (self, league) {
            (Self::Today, League::Captains) => ["The Captain the game ships with", ""],
            (Self::Today, League::Generals) => ["The General the game ships with", ""],
            (Self::Idle, League::Captains) => ["Gives no order and buys nobody", ""],
            (Self::Idle, League::Generals) => ["Gives no order", ""],
            (Self::Candidate(i), _) => CANDIDATES.get(i).map_or([""; 2], |c| [c.idea, c.source]),
            #[cfg(test)]
            (Self::Broken | Self::Deadly(_), _) => [""; 2],
        }
    }

    pub fn entered(self) -> bool {
        !matches!(self, Self::Today | Self::Idle)
    }

    pub fn captain(self) -> Arc<dyn CaptainMind> {
        let mind: Arc<dyn CaptainMind> = match self {
            Self::Idle => Arc::new(Idle),
            #[cfg(test)]
            Self::Broken => Arc::new(super::tests::crash::Broken),
            #[cfg(test)]
            Self::Deadly(how) => Arc::new(how),
            Self::Today => Arc::new(TodaysCaptain),
            Self::Candidate(i) => match CANDIDATES[i].build {
                Build::Captain(build) => build(),
                _ => unreachable!("a mind of the other league"),
            },
        };
        Arc::new(Counted(mind))
    }

    pub fn general(self) -> Arc<dyn GeneralMind> {
        let mind: Arc<dyn GeneralMind> = match self {
            Self::Idle => Arc::new(Idle),
            #[cfg(test)]
            Self::Broken => Arc::new(super::tests::crash::Broken),
            #[cfg(test)]
            Self::Deadly(how) => Arc::new(how),
            Self::Today => Arc::new(TodaysGeneral),
            Self::Candidate(i) => match CANDIDATES[i].build {
                Build::General(build) => build(),
                _ => unreachable!("a mind of the other league"),
            },
        };
        Arc::new(Counted(mind))
    }
}

/// Everyone in the league, or today's mind with the named ones.
pub(super) fn chosen(league: League, names: &[String]) -> Result<Vec<Who>, String> {
    let entered = CANDIDATES.iter().enumerate().filter(|(_, c)| {
        matches!(
            (league, &c.build),
            (League::Captains, Build::Captain(_)) | (League::Generals, Build::General(_))
        )
    });
    let all: Vec<_> = [Who::Today, Who::Idle]
        .into_iter()
        .chain(entered.map(|(i, _)| Who::Candidate(i)))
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
