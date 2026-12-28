//! The AI levels a new game offers: for each weight class of the tournament
//! (docs/ai-league.md) the best AI this build has, with the rating the league gave it.
//! A level is the computing time an AI may take per decision, not a measure of its
//! strength. The mix gives the seats of a game several of the strongest AIs, each of
//! another family.
use aoe_sdk::program::Player;

use crate::Config;

pub(crate) mod harvest_ledger;
pub(crate) mod iron_castle_tide;
pub(crate) mod knight_wave_harvest;
pub(crate) mod storm_and_tide;
pub(crate) mod wind_behind_the_swords;

/// The id of today's AI, the one a seat without an entry plays.
pub const TODAY: &str = "default";
pub const TODAY_NAME: &str = "Today's AI";

/// The weight classes, lightest first.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Level {
    /// Up to 0.6 ms of computing per decision.
    Light,
    /// Up to 1.2 ms.
    Middle,
    /// Up to 25 ms.
    Heavy,
}

impl Level {
    pub const ALL: [Self; 3] = [Self::Light, Self::Middle, Self::Heavy];

    /// The word the match request, the admin summary and the page use.
    pub fn name(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Middle => "middle",
            Self::Heavy => "heavy",
        }
    }
}

/// How an entry's AI plays a seat.
#[derive(Clone, Copy, Debug)]
pub enum Play {
    /// The everyday [`Brain`](crate::Brain) with these tunables.
    Brain(fn() -> Config),
    /// An optional league player. Available in the mix only.
    Pool {
        decision_hz: f64,
        make: fn() -> Box<dyn Player + Send + Sync>,
    },
    /// A tournament winner's own player, and how often it decides per second.
    Player {
        decision_hz: f64,
        make: fn() -> Box<dyn Player + Send + Sync>,
    },
}

/// One level and the AI that plays it.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub level: Level,
    /// The AI's id in the tournament, kept in saved games: unique in a list.
    pub id: &'static str,
    pub name: &'static str,
    /// The league's rating: today's AI is 1500 by definition.
    pub rating: f64,
    /// One standard deviation of the rating.
    pub uncertainty: f64,
    /// The family of an AI that plays in the mix, one AI of each; `None` keeps it out.
    pub family: Option<&'static str>,
    pub play: Play,
}

/// The AIs of this build. A merged tournament winner gets a row here, with the rating
/// and uncertainty of the league's own results (docs/ai-league.md).
pub const LEVELS: &[Entry] = &[
    Entry {
        level: Level::Light,
        id: TODAY,
        name: TODAY_NAME,
        rating: 1500.0,
        uncertainty: 0.0,
        family: None,
        play: Play::Brain(Config::default),
    },
    Entry {
        level: Level::Middle,
        id: "r2_024_a_better_harvest_guard_bad_s",
        name: "Harvest Ledger",
        rating: 1620.6,
        uncertainty: 21.5,
        family: Some("economy first"),
        play: Play::Player {
            decision_hz: 2.0,
            make: harvest_ledger::player,
        },
    },
    Entry {
        level: Level::Light,
        id: "r3_113_a_better_early_castle_tide",
        name: "Iron Castle Tide",
        rating: 1624.0,
        uncertainty: 22.0,
        family: Some("infantry tide"),
        play: Play::Player {
            decision_hz: 2.0,
            make: iron_castle_tide::player,
        },
    },
    Entry {
        level: Level::Light,
        id: "r3_117_wind_over_the_forts_and_war",
        name: "Wind behind the Swords",
        rating: 1594.0,
        uncertainty: 25.0,
        family: Some("horse archer"),
        play: Play::Player {
            decision_hz: 2.0,
            make: wind_behind_the_swords::player,
        },
    },
    Entry {
        level: Level::Light,
        id: "r2_039_guarded_knight_wave_and_harv",
        name: "Knight Wave Harvest",
        rating: 1586.0,
        uncertainty: 17.0,
        family: Some("knight wave"),
        play: Play::Player {
            decision_hz: 2.0,
            make: knight_wave_harvest::player,
        },
    },
    Entry {
        level: Level::Middle,
        id: "r3_087_arrow_storm_and_infantry_tid",
        name: "Storm and Tide",
        rating: 1601.0,
        uncertainty: 24.0,
        family: Some("arrow storm"),
        play: Play::Player {
            decision_hz: 2.0,
            make: storm_and_tide::player,
        },
    },
];

static PLAY_BUILD: std::sync::OnceLock<Vec<Entry>> = std::sync::OnceLock::new();

/// Called once by the optional play binary before it starts the server.
pub fn install_pool(pool: &[Entry]) -> Result<(), &'static str> {
    let list = with_pool(pool)?;
    PLAY_BUILD
        .set(list)
        .map_err(|_| "AI pool already installed")
}

fn with_pool(pool: &[Entry]) -> Result<Vec<Entry>, &'static str> {
    let mut list = LEVELS.to_vec();
    for entry in pool {
        if entry.level == Level::Heavy
            || entry.family.is_none()
            || !matches!(entry.play, Play::Pool { .. })
            || list.iter().any(|other| other.id == entry.id)
        {
            return Err("invalid pool entry");
        }
        list.push(*entry);
    }
    if !pool.is_empty() {
        list[0].family = Some(TODAY);
    }
    Ok(list)
}

/// All playable AIs, including the optional batch when linked.
pub fn playable() -> &'static [Entry] {
    PLAY_BUILD.get().map_or(LEVELS, Vec::as_slice)
}

/// Whether two AIs play differently: their ratings are further apart than both
/// uncertainties together, the league's test for "clearly better".
pub fn differ(one: &Entry, other: &Entry) -> bool {
    (one.rating - other.rating).abs() > one.uncertainty.hypot(other.uncertainty)
}

/// The entries a player may choose, lightest first. An entry is left out when it does
/// not differ from a lighter one, or its level is already taken. With fewer than two
/// there is nothing to choose.
pub fn offered(list: &[Entry]) -> Vec<&Entry> {
    let mut lightest_first: Vec<&Entry> = list
        .iter()
        .filter(|e| !matches!(e.play, Play::Pool { .. }))
        .collect();
    lightest_first.sort_by_key(|entry| entry.level);
    let mut offered: Vec<&Entry> = Vec::new();
    for entry in lightest_first {
        if offered
            .iter()
            .all(|kept| kept.level != entry.level && differ(kept, entry))
        {
            offered.push(entry);
        }
    }
    offered
}

/// The AI of a seat nobody chose one for: the strongest offered that thinks no longer
/// than a middle one, for hundreds of them share a computer. A heavy AI plays only
/// when chosen, or when there is no other.
pub fn usual(list: &[Entry]) -> Option<&Entry> {
    let mut offered = offered(list);
    if offered.iter().any(|entry| entry.level < Level::Heavy) {
        offered.retain(|entry| entry.level < Level::Heavy);
    }
    offered
        .into_iter()
        .max_by(|one, other| one.rating.total_cmp(&other.rating))
}

/// The AIs of the mix: nothing unless there are two.
pub fn mix(list: &[Entry]) -> Vec<&Entry> {
    let mix: Vec<_> = list.iter().filter(|entry| entry.family.is_some()).collect();
    if mix.len() < 2 { Vec::new() } else { mix }
}

/// The AI of each of `seats` seats of a mix: every AI plays as many as any other, or one
/// more, and the seed says who sits where. The same seed gives the same seats.
pub fn deal(list: &[Entry], seats: usize, seed: u64) -> Vec<&Entry> {
    let mut state = seed;
    let mut order = mix(list);
    shuffle(&mut order, &mut state);
    let mut dealt: Vec<_> = order.into_iter().cycle().take(seats).collect();
    shuffle(&mut dealt, &mut state);
    dealt
}

fn shuffle<T>(items: &mut [T], state: &mut u64) {
    for last in (1..items.len()).rev() {
        items.swap(last, (splitmix(state) % (last as u64 + 1)) as usize);
    }
}

/// The next number of a `SplitMix64` sequence.
fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// The offered entry of the level a request names, or why there is none.
pub fn resolve<'a>(list: &'a [Entry], name: &str) -> Result<&'a Entry, String> {
    let Some(level) = Level::ALL.into_iter().find(|level| level.name() == name) else {
        let shown: String = name.chars().take(16).collect();
        return Err(format!(
            "unknown AI level {shown:?}: choose light, middle or heavy"
        ));
    };
    let offered = offered(list);
    offered
        .iter()
        .copied()
        .find(|entry| entry.level == level)
        .ok_or_else(|| {
            let available: Vec<_> = offered.iter().map(|entry| entry.level.name()).collect();
            format!(
                "the {name} AI level is not available on this server (available: {})",
                available.join(", ")
            )
        })
}

#[cfg(test)]
mod tests;
