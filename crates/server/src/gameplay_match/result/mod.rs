//! The result of a match as the AI ladder reads it (`game_result`): who won and how, the order
//! the seats were eliminated in, and each seat's closeness to victory and its features once a
//! minute of game time (`closeness.rs`, `features.rs`). `HeadlessMatch::play_to_result` produces
//! it; the admin summary reads the same evaluation for the live match.
mod closeness;
mod features;
#[cfg(test)]
mod tests;

use aoe_core::PlayerId;
use aoe_simulation::{GameWorld, RelicVictory};
use closeness::{Outcome, closeness};
use features::Seat;
pub(crate) use features::keeps_alive;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// The version of the record's shape. One current version: a change to the record changes this
/// number in place, with the ladder that reads it.
pub const SCHEMA: u32 = 3;

/// How the match ended, or `TickCap` when it was stopped with nobody decided.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    /// The relic countdown ran out for its holder (or its allies).
    RelicVictory,
    /// Every other seat was eliminated.
    LastStanding,
    /// Nobody is left alive.
    NoSurvivor,
    /// The tick cap came first.
    TickCap,
}

/// One seat at one sample.
#[derive(Clone, Debug, PartialEq, Serialize, serde::Deserialize)]
pub struct SeatSample {
    pub player: u16,
    pub alive: bool,
    pub closeness: f64,
    pub features: BTreeMap<String, f64>,
    /// Living units and completed buildings by kind.
    pub census: BTreeMap<String, u32>,
}

/// Every seat at one tick.
#[derive(Clone, Debug, PartialEq, Serialize, serde::Deserialize)]
pub struct Sample {
    pub tick: u64,
    pub seats: Vec<SeatSample>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, serde::Deserialize)]
pub struct Elimination {
    pub player: u16,
    /// The first sample at which the seat could no longer act (`Seat::alive`). Seats eliminated at the
    /// same tick are tied: their order in `elimination_order` (player id) is no placement.
    pub tick: u64,
}

/// One game, as the ladder records it. It holds no wall-clock time or worker count: the same
/// seeds give the same record at any worker count.
#[derive(Clone, Debug, PartialEq, Serialize, serde::Deserialize)]
pub struct GameResult {
    pub schema: u32,
    pub tick_hz: u32,
    pub condition: Condition,
    /// The tick the game stopped at.
    pub ended_at_tick: u64,
    pub winners: Vec<u16>,
    pub elimination_order: Vec<Elimination>,
    /// One sample per sample period, the last at `ended_at_tick`.
    pub series: Vec<Sample>,
    /// The names in the censuses of units that only a civilisation brings.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub own_units: BTreeSet<String>,
}

/// The world's state read for the score: who has decided it, and every seat's closeness.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Evaluation {
    pub decided: Option<(Condition, Vec<PlayerId>)>,
    pub seats: Vec<Seat>,
    pub closeness: Vec<f64>,
}

/// Reads `world` for the seats `players`. The weights come from the data file; a file that does
/// not parse is a build error, caught by the tests.
pub(crate) fn evaluate(world: &GameWorld, players: &[PlayerId], tick_hz: u32) -> Evaluation {
    evaluate_since_start(world, players, tick_hz, &[])
}

fn evaluate_since_start(
    world: &GameWorld,
    players: &[PlayerId],
    tick_hz: u32,
    saved: &[[u64; 2]],
) -> Evaluation {
    let weights = closeness::weights().expect("closeness_weights.json is valid");
    let mut seats = features::read(world, players, tick_hz);
    // Combat telemetry begins again on load. Closeness needs the same
    // whole-game counters that the league and the timeline will see.
    for (seat, &[kills, losses]) in seats.iter_mut().zip(saved) {
        seat.features.kills += kills as f64;
        seat.features.losses += losses as f64;
    }
    let decided = decision(world, &seats, players.len());
    let outcome = Outcome {
        winners: decided
            .as_ref()
            .map(|(_, winners)| winners.clone())
            .unwrap_or_default(),
    };
    let closeness = closeness(&seats, weights, outcome);
    Evaluation {
        decided,
        seats,
        closeness,
    }
}

/// The seats of `players` that can still act (`Seat::alive`).
pub(crate) fn living(world: &GameWorld, players: &[PlayerId], tick_hz: u32) -> Vec<PlayerId> {
    features::read(world, players, tick_hz)
        .into_iter()
        .filter(|seat| seat.alive)
        .map(|seat| seat.player)
        .collect()
}

/// What a realm has made of itself, cheap and deterministic: credited deliveries over the last
/// minute (never the stock), living units, buildings, researched technologies and age. A realm
/// whose Stewards keep gathering, building, training and researching changes it; a stalled one
/// does not. Read only for seats that are already command-quiet.
pub(crate) fn progress(world: &GameWorld, players: &[PlayerId]) -> Vec<(PlayerId, [u64; 8])> {
    let mut counts: BTreeMap<PlayerId, [u64; 2]> = players.iter().map(|&p| (p, [0; 2])).collect();
    for unit in world
        .units()
        .filter(|u| u.hp > 0 && !world.is_deserter(u.id))
    {
        if let Some(c) = counts.get_mut(&unit.player) {
            c[0] += world.file_size(unit.id) as u64;
        }
    }
    for building in world.buildings().filter(|b| b.hp > 0) {
        if let Some(c) = counts.get_mut(&building.player) {
            c[1] += 1;
        }
    }
    players
        .iter()
        .map(|&player| {
            let [food, wood, gold, stone] = world.recent_deliveries(player);
            let [units, buildings] = counts[&player];
            let (techs, age) = world
                .players()
                .find(|e| e.player == player)
                .map_or((0, 0), |e| {
                    (u64::from(e.researched.count_ones()), e.age as u64)
                });
            (
                player,
                [food, wood, gold, stone, units, buildings, techs, age],
            )
        })
        .collect()
}

fn decision(world: &GameWorld, seats: &[Seat], total: usize) -> Option<(Condition, Vec<PlayerId>)> {
    if let Some(RelicVictory::Won(winner)) = world.relic_victory() {
        let mut winners = world.relic_victors().to_vec();
        if winners.is_empty() {
            winners.push(winner);
        }
        return Some((Condition::RelicVictory, winners));
    }
    let alive: Vec<PlayerId> = seats
        .iter()
        .filter(|seat| seat.alive)
        .map(|seat| seat.player)
        .collect();
    match alive.as_slice() {
        [] => Some((Condition::NoSurvivor, Vec::new())),
        [only] if total > 1 => Some((Condition::LastStanding, vec![*only])),
        _ => None,
    }
}

/// The samples of one game in progress, and who has been eliminated so far.
pub(crate) struct ResultLog {
    tick_hz: u32,
    pub(crate) saved_combat: Vec<[u64; 2]>,
    players: Vec<PlayerId>,
    eliminated: Vec<Elimination>,
    samples: Vec<Sample>,
    decided: Option<(Condition, Vec<PlayerId>)>,
    own_units: BTreeSet<String>,
}

impl ResultLog {
    pub(crate) fn new(tick_hz: u32, players: Vec<PlayerId>) -> Self {
        Self {
            tick_hz,
            saved_combat: Vec::new(),
            players,
            eliminated: Vec::new(),
            samples: Vec::new(),
            decided: None,
            own_units: BTreeSet::new(),
        }
    }

    /// Whether a sample has decided the game, so the caller can stop.
    pub(crate) fn decided(&self) -> bool {
        self.decided.is_some()
    }

    /// The seats already eliminated.
    pub(crate) fn eliminated(&self) -> impl Iterator<Item = u16> {
        self.eliminated.iter().map(|elimination| elimination.player)
    }

    /// Adds the state of `world` as a sample. A sample at the tick of the last one is not added twice.
    pub(crate) fn observe(&mut self, world: &GameWorld) {
        let tick = world.tick().0;
        if self.samples.last().is_some_and(|last| last.tick == tick) {
            return;
        }
        let evaluation =
            evaluate_since_start(world, &self.players, self.tick_hz, &self.saved_combat);
        for seat in evaluation.seats.iter().filter(|seat| !seat.alive) {
            if !self.eliminated.iter().any(|e| e.player == seat.player.0) {
                self.eliminated.push(Elimination {
                    player: seat.player.0,
                    tick,
                });
            }
        }
        let names = world.kind_names();
        let seats: Vec<SeatSample> = evaluation
            .seats
            .iter()
            .zip(&evaluation.closeness)
            .zip(features::census(world, &self.players))
            .map(|((seat, &closeness), census)| SeatSample {
                player: seat.player.0,
                alive: seat.alive,
                closeness,
                features: seat
                    .features
                    .named()
                    .into_iter()
                    .map(|(key, value)| (key.to_owned(), value))
                    .collect(),
                census,
            })
            .collect();
        self.own_units.extend(
            seats
                .iter()
                .flat_map(|seat| seat.census.keys())
                .filter(|name| names.is_civilisation_unit(name))
                .cloned(),
        );
        self.samples.push(Sample { tick, seats });
        if evaluation.decided.is_some() {
            self.decided = evaluation.decided;
        }
    }

    /// The record of the game observed so far.
    pub(crate) fn finish(self) -> GameResult {
        let ended_at_tick = self.samples.last().map_or(0, |sample| sample.tick);
        let (condition, mut winners) = self.decided.unwrap_or((Condition::TickCap, Vec::new()));
        winners.sort_unstable();
        GameResult {
            schema: SCHEMA,
            tick_hz: self.tick_hz,
            condition,
            ended_at_tick,
            own_units: self.own_units,
            winners: winners.into_iter().map(|p| p.0).collect(),
            elimination_order: self.eliminated,
            series: self.samples,
        }
    }
}
