//! The scenarios of the game score: data, not code. A scenario says how the
//! match starts, how many ticks are played and which windows of them are
//! reported; the runner plays any of them the same way. A new scenario is one
//! more constant below, plus a `Start` when it needs a different beginning.
use super::staging::Staging;
use std::collections::BTreeSet;

mod anatolia;
#[cfg(test)]
mod tests;

/// How a match begins.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Start {
    /// One village per seat, every seat from the first minute.
    Fresh,
    /// The owner's late game seeded around every village (`late_game.rs`),
    /// at this scale in percent.
    LateGame { percent: u32 },
    /// No village and no AI seat: armies placed and ordered by hand at a real choke of the map
    /// (`staging`), played with the clock and nothing else.
    Staged(&'static Staging),
    /// A stage of the nightly benchmark game (`gates/benchmark/stages.json`), read from the stage
    /// directory: its list is laid on its map, every seat's AI starts again from what it owns, the
    /// match settles, then it is measured.
    Stage(&'static str),
}

/// A window of a run: ticks `from + 1` through `to`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Span {
    pub id: &'static str,
    pub from: u64,
    pub to: u64,
}

#[derive(Debug)]
pub(super) struct Scenario {
    pub id: &'static str,
    pub start: Start,
    /// Ticks played, warm-up included.
    pub ticks: u64,
    /// The windows reported besides the whole run.
    pub spans: &'static [Span],
    /// Hash the world every this many ticks, to compare runs.
    pub hash_every: u64,
    /// Take the census every this many ticks.
    pub sample_every: u64,
}

/// One fresh 100-seat game, played the way a server plays it, for sixteen game
/// minutes and forty seconds. The early game is game time 1:40 to 5:00 (ticks
/// 1,000 to 3,000) and the middle game 13:20 to 16:40 (ticks 8,000 to 10,000).
pub(super) const NATURAL: Scenario = Scenario {
    id: "natural",
    start: Start::Fresh,
    ticks: 10_000,
    spans: &[
        Span {
            id: "early",
            from: 1_000,
            to: 3_000,
        },
        Span {
            id: "middle",
            from: 8_000,
            to: 10_000,
        },
    ],
    hash_every: 10,
    sample_every: 50,
};

/// The owner's late game seeded on every village (about 9,600 units at the
/// full recipe), every seat played by the Rust AI. The first game minute is
/// the warm-up: the 3,800 villagers all walk to work at once and the AI
/// brains take their first decisions. The Steward and the Captain start
/// working and the armies meet in the second minute, which is the window.
pub(super) const LATE: Scenario = Scenario {
    id: "late",
    start: Start::LateGame { percent: 100 },
    ticks: 1_200,
    spans: &[Span {
        id: "late",
        from: 600,
        to: 1_200,
    }],
    hash_every: 10,
    sample_every: 50,
};

/// An army of Militia crosses the real choke of `anatolia::CHOKE`, ordered to the far side as one
/// formation: the ability to cross a choke, with nothing else going on. The window is the whole
/// run: the army has crossed and arrived long before its end (about 1,100 ticks, measured).
pub(super) const MARCH: Scenario = Scenario {
    id: "march",
    start: Start::Staged(&anatolia::MARCH),
    ticks: 2_400,
    spans: &[Span {
        id: "crossing",
        from: 0,
        to: 2_400,
    }],
    hash_every: 10,
    sample_every: 50,
};

/// Two mixed armies ordered across the same choke from opposite sides, attack-moving: they meet in
/// the neck. The window is the whole run, seven and a half game minutes.
pub(super) const BATTLE: Scenario = Scenario {
    id: "battle",
    start: Start::Staged(&anatolia::BATTLE),
    ticks: 4_500,
    spans: &[Span {
        id: "fight",
        from: 0,
        to: 4_500,
    }],
    hash_every: 10,
    sample_every: 50,
};

/// Ticks a stage plays before it is measured, and ticks measured: `settle` and `measure` of
/// `gates/benchmark/stages.json` (a test holds them equal).
pub(super) const STAGE_SETTLE: u64 = 1_200;
pub(super) const STAGE_MEASURE: u64 = 600;
const MEASURED: &[Span] = &[Span {
    id: "measure",
    from: STAGE_SETTLE,
    to: STAGE_SETTLE + STAGE_MEASURE,
}];

/// A match played from the stage `stage` of the nightly benchmark game, on that game's map.
const fn from_stage(id: &'static str, stage: &'static str) -> Scenario {
    Scenario {
        id,
        start: Start::Stage(stage),
        ticks: STAGE_SETTLE + STAGE_MEASURE,
        spans: MEASURED,
        hash_every: 10,
        sample_every: 50,
    }
}

pub(super) const STAGE_EARLY: Scenario = from_stage("stage-early", "early");
pub(super) const STAGE_MIDDLE: Scenario = from_stage("stage-middle", "middle");
pub(super) const STAGE_LATE: Scenario = from_stage("stage-late", "late");

/// Every scenario, in the order of the report.
pub(super) const ALL: [&Scenario; 7] = [
    &NATURAL,
    &LATE,
    &MARCH,
    &BATTLE,
    &STAGE_EARLY,
    &STAGE_MIDDLE,
    &STAGE_LATE,
];

pub(super) fn find(id: &str) -> Result<&'static Scenario, String> {
    ALL.iter()
        .find(|scenario| scenario.id == id)
        .copied()
        .ok_or_else(|| {
            let known: Vec<_> = ALL.iter().map(|scenario| scenario.id).collect();
            format!("game-score: no scenario {id:?}, the scenarios are {known:?}")
        })
}

/// The scenarios `make game-score` plays when none is named, on the map `map_hash`: every one that
/// is a scenario of that map (the staged ones are scenarios of one map each) and not `by_name`.
pub(super) fn calibration_set(map_hash: &str) -> Vec<&'static Scenario> {
    ALL.iter()
        .copied()
        .filter(|scenario| !scenario.by_name())
        .filter(|scenario| scenario.applies_to(map_hash).is_ok())
        .collect()
}

impl Scenario {
    /// Whether it is played only when named: the stages need the nightly game's lists.
    pub fn by_name(&self) -> bool {
        matches!(self.start, Start::Stage(_))
    }

    /// The windows of a run of `ticks` ticks: those of the scenario that fit,
    /// then the whole run (`whole`).
    pub fn spans_for(&self, ticks: u64) -> Vec<Span> {
        let mut spans: Vec<Span> = self
            .spans
            .iter()
            .filter(|span| span.to <= ticks)
            .copied()
            .collect();
        spans.push(Span {
            id: "whole",
            from: 0,
            to: ticks,
        });
        spans
    }

    /// The ticks a run of `ticks` ticks takes a census at: every
    /// `sample_every`, every game minute, both ends of every
    /// window, the start and the end.
    pub fn sample_ticks(&self, ticks: u64, sample_every: u64) -> BTreeSet<u64> {
        let every = sample_every.max(1);
        let mut at: BTreeSet<u64> = (0..=ticks).step_by(every as usize).collect();
        at.extend((0..=ticks).step_by(super::windows::TICKS_PER_MINUTE as usize));
        for span in self.spans_for(ticks) {
            at.extend([span.from, span.to]);
        }
        at.insert(ticks);
        at
    }

    /// The scale of the late-game recipe, `over` (a flag) taking precedence.
    pub fn late_percent(&self, over: Option<u32>) -> Option<u32> {
        match self.start {
            Start::Fresh | Start::Staged(_) | Start::Stage(_) => None,
            Start::LateGame { percent } => Some(over.unwrap_or(percent)),
        }
    }

    /// The map a staged scenario is staged on, by content hash; `None` for a match any map can host.
    #[cfg(test)]
    pub fn map(&self) -> Option<&'static str> {
        match self.start {
            Start::Staged(staging) => Some(staging.map),
            _ => None,
        }
    }

    /// Whether the scenario can be played on the map `map_hash`: the matches played by the AI can
    /// be played on any, a staged one only on the map its choke was surveyed on.
    pub fn applies_to(&self, map_hash: &str) -> Result<(), String> {
        match self.start {
            Start::Staged(staging) if staging.map != map_hash => Err(format!(
                "game-score: the scenario {} is staged at a choke of map {}, not of {}",
                self.id,
                &staging.map[..8.min(staging.map.len())],
                &map_hash[..8.min(map_hash.len())]
            )),
            _ => Ok(()),
        }
    }

    /// Seats in the match: `requested` (a flag) for a match played by the AI, the armies' own for
    /// a staged scenario.
    pub fn seats(&self, requested: usize) -> usize {
        match self.start {
            Start::Staged(staging) => staging.seats(),
            _ => requested,
        }
    }

    /// Whether the scenario has the number at `path` (of `service`, as the report names it): the
    /// choke numbers only a staged scenario has, the fight numbers only one with two armies.
    pub fn measures(&self, path: &str) -> bool {
        match (path.split('.').next(), self.start) {
            (Some("choke"), Start::Staged(_)) => true,
            (Some("battle"), Start::Staged(staging)) => staging.seats() > 1,
            (Some("necks"), Start::Stage(_)) => true,
            (Some("choke" | "battle" | "necks"), _) => false,
            _ => true,
        }
    }
}
