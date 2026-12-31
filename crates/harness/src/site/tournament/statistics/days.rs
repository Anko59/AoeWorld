//! What each day of play adds up to, and what a minute of a game looks like. Everything is a sum
//! with the number it is a sum over, so the page can put any days together.
use super::{input::Game, kinds::Kinds};
use serde::Serialize;
use std::collections::BTreeMap;

/// Minutes between two points of a line through a game.
pub(super) const STEP: u32 = 5;
/// Games run 60, 90 or 150 minutes. The lines through a game come from those of 90 or more alone,
/// so that no step shows where the shorter ones end.
const LINE_END: u32 = 90;
const SLOTS: usize = (LINE_END / STEP) as usize + 1;
/// Days are compared on the first hour of each game: the set length changed between them, and a
/// day of longer games must not read as a change in play.
const HOUR: u32 = 60;
/// The minute at which the days are compared for Villagers.
const HALF_HOUR: u32 = 30;

pub(super) type ByKind = BTreeMap<usize, u64>;

fn add(into: &mut ByKind, kind: usize, n: u64) {
    if n > 0 {
        *into.entry(kind).or_default() += n;
    }
}

/// What a day adds up to. All of it is of games that start from nothing, and of their first hour,
/// but for the civilisation counts, the winners, the ends and who killed what.
#[derive(Debug, Default, Serialize)]
pub(super) struct Day {
    pub(super) games: u32,
    /// Every ranked game with civilisations, and without.
    pub(super) civ_games: u32,
    pub(super) plain_games: u32,
    /// Those with an event log: the base of every figure under `log_`.
    pub(super) logs: u32,
    pub(super) water_games: u32,
    pub(super) water_logs: u32,
    pub(super) realms: u32,
    /// Realms alive after an hour, and the minutes of that hour the realms lasted.
    pub(super) alive: u64,
    pub(super) lived: f64,
    /// By set length in minutes: games, and realms still alive at their end.
    pub(super) ends: BTreeMap<u32, [u64; 2]>,
    pub(super) kills: u64,
    pub(super) won: u32,
    /// Games won by whoever led at minute 30, of those that had a winner and got that far.
    pub(super) led: u32,
    pub(super) led_of: u32,
    /// Realms that reached Feudal, Castle and Imperial, and the minutes they took together.
    pub(super) aged: [u32; 3],
    pub(super) age_minutes: [u64; 3],
    /// Villagers and living realms at minute 30.
    pub(super) villagers: u64,
    pub(super) villager_realms: u64,
    /// The most of each kind standing at one time in a game, added over the games.
    pub(super) fielded: ByKind,
    pub(super) water_fielded: ByKind,
    pub(super) log_trained: ByKind,
    pub(super) log_water_trained: ByKind,
    pub(super) log_killed_by: ByKind,
    pub(super) log_towns: u64,
    pub(super) log_razed: u64,
    pub(super) log_monks: u64,
    pub(super) log_changed: u64,
    /// Villagers at work of any sort and idle, counted every five minutes.
    pub(super) log_tasks: BTreeMap<String, u64>,
    /// The resource Villagers were on, and what living realms delivered by resource.
    pub(super) log_gathers: BTreeMap<String, u64>,
    pub(super) log_delivered: [u64; 5],
}

#[derive(Debug, Default, Serialize)]
pub(super) struct Minute {
    /// Games still running, the realms they began with and those alive.
    pub(super) games: u32,
    pub(super) realms: u32,
    pub(super) alive: u64,
    pub(super) logs: u32,
    pub(super) units: ByKind,
    pub(super) log_trained: ByKind,
    pub(super) log_tasks: BTreeMap<String, u64>,
    /// Living realms, their food, wood, gold and stone, and what they delivered in a minute.
    pub(super) log_stock: [u64; 6],
    pub(super) log_delivered: [u64; 5],
}

fn within_hour(minute: &str) -> bool {
    minute.parse::<u32>().is_ok_and(|minute| minute < HOUR)
}

/// Counts under the first minute of five, added up to the hour.
fn first_hour(buckets: &BTreeMap<String, u64>) -> u64 {
    let early = buckets.iter().filter(|(minute, _)| within_hour(minute));
    early.map(|(_, n)| n).sum()
}

fn minute_slot(minute: &str) -> Option<usize> {
    let slot = (minute.parse::<u32>().ok()? / STEP) as usize;
    (slot < SLOTS).then_some(slot)
}

/// The set length of a game of this many minutes: one won early counts with those that ran it out.
fn set_length(minutes: f64) -> u32 {
    [HOUR, LINE_END, 150]
        .into_iter()
        .find(|&length| minutes <= f64::from(length) + 0.5)
        .unwrap_or(minutes.round() as u32)
}

pub(super) fn add_game(day: &mut Day, minutes: &mut Vec<Minute>, kinds: &mut Kinds, game: &Game) {
    day.civ_games += u32::from(game.civilised());
    day.plain_games += u32::from(!game.civilised());
    // A game that goes on from another starts in the middle: it has no minute one of its own.
    if game.from_minute > 0 {
        return;
    }
    let water = game.map.water;
    let hour = f64::from(HOUR).min(game.minutes);
    day.games += 1;
    day.water_games += u32::from(water);
    day.realms += game.seats.len() as u32;
    let alive_at = |minute: u32| {
        let last = game.alive.len().saturating_sub(1);
        u64::from(
            game.alive
                .get(last.min(minute as usize))
                .copied()
                .unwrap_or_default(),
        )
    };
    day.alive += alive_at(HOUR);
    let end = day.ends.entry(set_length(game.minutes)).or_default();
    end[0] += 1;
    end[1] += alive_at(u32::MAX);
    let early = game
        .at
        .iter()
        .zip(&game.kills)
        .take_while(|&(&at, _)| at <= HOUR);
    day.kills += early.last().map_or(0, |(_, &kills)| kills);
    day.won += u32::from(game.won);
    if let (Some(lead), true) = (game.lead, game.won) {
        day.led_of += 1;
        day.led += u32::from(game.seats.get(lead).is_some_and(|s| s.place == 1));
    }
    for seat in &game.seats {
        day.lived += seat.out.unwrap_or(hour).min(hour);
        for (age, at) in seat.ages.iter().enumerate() {
            if let Some(at) = at.filter(|&at| at <= HOUR) {
                day.aged[age] += 1;
                day.age_minutes[age] += u64::from(at);
            }
        }
    }
    let lined = game.minutes >= f64::from(LINE_END);
    let mut most = ByKind::new();
    for (&at, census) in game.at.iter().zip(&game.census) {
        let mut now = ByKind::new();
        for (key, &n) in census {
            add(&mut now, kinds.of(key, game), n);
        }
        if at <= HOUR {
            for (&kind, &n) in &now {
                let top = most.entry(kind).or_default();
                *top = (*top).max(n);
            }
        }
        let alive = alive_at(at);
        if at == HALF_HOUR {
            day.villagers += census.get("Villager").copied().unwrap_or_default();
            day.villager_realms += alive;
        }
        let slot = (at / STEP) as usize;
        if lined && slot < SLOTS {
            while minutes.len() <= slot {
                minutes.push(Minute::default());
            }
            let m = &mut minutes[slot];
            m.games += 1;
            m.realms += game.seats.len() as u32;
            m.alive += alive;
            m.logs += u32::from(game.events.is_some());
            for (kind, n) in now {
                add(&mut m.units, kind, n);
            }
        }
    }
    for (kind, n) in most {
        add(&mut day.fielded, kind, n);
        if water {
            add(&mut day.water_fielded, kind, n);
        }
    }
    add_events(day, minutes, kinds, game, lined);
}

/// What only an event log says.
fn add_events(day: &mut Day, minutes: &mut [Minute], kinds: &mut Kinds, game: &Game, lined: bool) {
    let Some(events) = &game.events else { return };
    let water = game.map.water;
    let at = |minute: &str| minute_slot(minute).filter(|_| lined);
    let sampled = |minute: &str| minute.parse::<u32>().is_ok_and(|minute| minute <= HOUR);
    day.logs += 1;
    day.water_logs += u32::from(water);
    day.log_towns += first_hour(&events.towns);
    day.log_razed += first_hour(&events.razed);
    day.log_monks += first_hour(&events.monks);
    day.log_changed += first_hour(&events.changed);
    for (key, buckets) in &events.trained {
        let kind = kinds.of(key, game);
        for (minute, &n) in buckets {
            if within_hour(minute) {
                add(&mut day.log_trained, kind, n);
                if water {
                    add(&mut day.log_water_trained, kind, n);
                }
            }
            if let Some(m) = at(minute).and_then(|s| minutes.get_mut(s)) {
                add(&mut m.log_trained, kind, n);
            }
        }
    }
    for (pair, &n) in &events.duels {
        if let Some((by, _)) = pair.split_once('>') {
            add(&mut day.log_killed_by, kinds.of(by, game), n);
        }
    }
    for (minute, tasks) in &events.tasks {
        for (task, &n) in tasks {
            if sampled(minute) {
                *day.log_tasks.entry(task.clone()).or_default() += n;
            }
            if let Some(m) = at(minute).and_then(|s| minutes.get_mut(s)) {
                *m.log_tasks.entry(task.clone()).or_default() += n;
            }
        }
    }
    for (minute, resources) in &events.gathers {
        if sampled(minute) {
            for (resource, &n) in resources {
                *day.log_gathers.entry(resource.clone()).or_default() += n;
            }
        }
    }
    for (minute, row) in &events.realms {
        if let Some(m) = at(minute).and_then(|s| minutes.get_mut(s)) {
            for (into, n) in m.log_stock.iter_mut().zip(row) {
                *into += n;
            }
        }
    }
    for (minute, row) in &events.delivered {
        if sampled(minute) {
            for (into, n) in day.log_delivered.iter_mut().zip(row) {
                *into += n;
            }
        }
        if let Some(m) = at(minute).and_then(|s| minutes.get_mut(s)) {
            for (into, n) in m.log_delivered.iter_mut().zip(row) {
                *into += n;
            }
        }
    }
}
