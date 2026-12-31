//! How each civilisation does, how much each AI uses its civilisation's own units, and how each
//! start on each map does, day by day.
use super::input::{self, Game, Land};
use serde::Serialize;
use std::{collections::BTreeMap, path::Path};

/// Of a day: games, games won, rivals beaten, rivals met, and the rivals an AI of its rating
/// would have beaten in those seats.
#[derive(Clone, Copy, Debug, Default)]
struct Tally {
    games: u32,
    wins: u32,
    beaten: f64,
    rivals: u32,
    expected: f64,
}

type Days = BTreeMap<usize, Tally>;

fn rows(days: &Days) -> Vec<[f64; 6]> {
    let tenth = |x: f64| (x * 10.0).round() / 10.0;
    days.iter()
        .map(|(&day, t)| {
            [
                day as f64,
                f64::from(t.games),
                f64::from(t.wins),
                tenth(t.beaten),
                f64::from(t.rivals),
                tenth(t.expected),
            ]
        })
        .collect()
}

/// The rivals seat `me` beat, a tie counting half.
fn beaten(game: &Game, me: usize) -> f64 {
    let mine = game.seats[me].place;
    game.seats
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != me)
        .map(|(_, other)| match other.place.cmp(&mine) {
            std::cmp::Ordering::Greater => 1.0,
            std::cmp::Ordering::Equal => 0.5,
            std::cmp::Ordering::Less => 0.0,
        })
        .sum()
}

/// The same as the ratings expect it: an AI without a rating is taken as average.
fn expected(game: &Game, me: usize, ratings: &BTreeMap<String, f64>) -> f64 {
    let of = |ai: &str| ratings.get(ai).copied().unwrap_or(1500.0);
    let mine = of(&game.seats[me].ai);
    game.seats
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != me)
        .map(|(_, other)| 1.0 / (1.0 + 10f64.powf((of(&other.ai) - mine) / 400.0)))
        .sum()
}

fn count(tally: &mut Tally, game: &Game, me: usize, ratings: &BTreeMap<String, f64>) {
    tally.games += 1;
    tally.wins += u32::from(game.won && game.seats[me].place == 1);
    tally.beaten += beaten(game, me);
    tally.rivals += game.seats.len() as u32 - 1;
    tally.expected += expected(game, me, ratings);
}

#[derive(Debug, Serialize)]
pub(super) struct Civ {
    name: String,
    days: Vec<[f64; 6]>,
}

pub(super) fn civs(games: &[(usize, &Game)], ratings: &BTreeMap<String, f64>) -> Vec<Civ> {
    let mut found: BTreeMap<&str, Days> = BTreeMap::new();
    for &(day, game) in games {
        for (me, seat) in game.seats.iter().enumerate() {
            if let Some(civ) = &seat.civ {
                let tally = found.entry(civ).or_default().entry(day).or_default();
                count(tally, game, me, ratings);
            }
        }
    }
    found
        .into_iter()
        .map(|(name, days)| Civ {
            name: name.to_owned(),
            days: rows(&days),
        })
        .collect()
}

#[derive(Debug, Serialize)]
pub(super) struct Ai {
    name: String,
    /// Day, seats with a civilisation, soldier minutes and those of its own units.
    days: Vec<[u64; 4]>,
}

/// Only games that had civilisations: without one there is no own unit to train.
pub(super) fn own_units(games: &[(usize, &Game)], names: &BTreeMap<String, String>) -> Vec<Ai> {
    let mut found: BTreeMap<&str, BTreeMap<usize, [u64; 3]>> = BTreeMap::new();
    for &(day, game) in games {
        for seat in game.seats.iter().filter(|s| s.civ.is_some()) {
            let row = found.entry(&seat.ai).or_default().entry(day).or_default();
            row[0] += 1;
            row[1] += seat.soldier_minutes;
            row[2] += seat.own_minutes;
        }
    }
    found
        .into_iter()
        .map(|(id, days)| Ai {
            name: names
                .get(id)
                .cloned()
                .unwrap_or_else(|| "Unnamed AI".to_owned()),
            days: days
                .into_iter()
                .map(|(day, [seats, all, own])| [day as u64, seats, all, own])
                .collect(),
        })
        .collect()
}

#[derive(Debug, Serialize)]
pub(super) struct Start {
    /// Tiles from the corner of the map.
    at: [i32; 2],
    days: Vec<[f64; 6]>,
}

#[derive(Debug, Serialize)]
pub(super) struct Place {
    name: String,
    side: u32,
    water: Vec<String>,
    /// Ranked games on it, and those of them whose starts are known.
    games: u32,
    placed: u32,
    starts: Vec<Start>,
}

/// Starts of the same map and seed are the same spots, so a game without an event log takes them
/// from one that has.
pub(super) fn places(
    games: &[(usize, &Game)],
    ratings: &BTreeMap<String, f64>,
    folder: &Path,
) -> Vec<Place> {
    let fresh: Vec<_> = games
        .iter()
        .filter(|(_, g)| g.from_minute == 0)
        .filter_map(|&(day, g)| Some((day, g, g.map.key()?)))
        .collect();
    let mut spots: BTreeMap<(&str, u64, usize), [i32; 2]> = BTreeMap::new();
    for (_, game, key) in &fresh {
        for (i, seat) in game.seats.iter().enumerate() {
            if let Some(at) = seat.start {
                spots.insert((key, game.seed, i), at);
            }
        }
    }
    type Found = (u32, u32, BTreeMap<[i32; 2], Days>);
    let mut maps: BTreeMap<&str, Found> = BTreeMap::new();
    for (day, game, key) in &fresh {
        let map = maps.entry(key).or_default();
        map.0 += 1;
        let mut known = false;
        for me in 0..game.seats.len() {
            if let Some(&at) = spots.get(&(key.as_str(), game.seed, me)) {
                known = true;
                let tally = map.2.entry(at).or_default().entry(*day).or_default();
                count(tally, game, me, ratings);
            }
        }
        map.1 += u32::from(known);
    }
    maps.into_iter()
        .filter_map(|(key, (games, placed, starts))| {
            let Land { name, cut, water } = input::land(folder, key)?;
            (placed > 0).then(|| Place {
                name,
                side: cut[2],
                water,
                games,
                placed,
                starts: starts
                    .into_iter()
                    .map(|(at, days)| Start {
                        at,
                        days: rows(&days),
                    })
                    .collect(),
            })
        })
        .collect()
}
