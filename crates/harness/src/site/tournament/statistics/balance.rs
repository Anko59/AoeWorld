//! What each kind of unit does for what it costs, who kills whom, how the managers live and the
//! games worth telling about. From the games with an event log, but the records.
use super::{input::Game, kinds::Kinds};
use serde::Serialize;
use std::collections::BTreeMap;

/// The square of who kills whom has this many kinds a side.
const SIDE: usize = 16;

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub(super) struct Unit {
    kind: usize,
    trained: u64,
    lost: u64,
    kills: u64,
    /// Base price of the units it killed, and of those trained; both 0 where its own is not public.
    destroyed: u64,
    spent: u64,
}

#[derive(Debug, Default, Serialize)]
pub(super) struct Balance {
    games: u32,
    units: Vec<Unit>,
    /// The kinds of the square, and killers by row against victims by column.
    square: Vec<usize>,
    kills: Vec<Vec<u64>>,
}

pub(super) fn balance(games: &[(usize, &Game)], kinds: &mut Kinds) -> Balance {
    let mut units: BTreeMap<usize, Unit> = BTreeMap::new();
    let mut duels: BTreeMap<(usize, usize), u64> = BTreeMap::new();
    let mut logs = 0;
    for &(_, game) in games {
        let Some(events) = &game.events else { continue };
        logs += 1;
        for (key, buckets) in &events.trained {
            let kind = kinds.of(key, game);
            let kind = kinds.line(kind);
            units.entry(kind).or_default().trained += buckets.values().sum::<u64>();
        }
        for (key, &n) in &events.lost {
            let kind = kinds.of(key, game);
            units.entry(kinds.line(kind)).or_default().lost += n;
        }
        for (pair, &n) in &events.duels {
            if let Some((by, victim)) = pair.split_once('>') {
                let (by, victim) = (kinds.of(by, game), kinds.of(victim, game));
                let pair = (kinds.line(by), kinds.line(victim));
                *duels.entry(pair).or_default() += n;
            }
        }
    }
    for (&(by, victim), &n) in &duels {
        let worth = kinds.list[victim].cost.unwrap_or_default();
        let unit = units.entry(by).or_default();
        unit.kills += n;
        unit.destroyed += n * u64::from(worth);
    }
    for (&kind, unit) in &mut units {
        unit.kind = kind;
        match kinds.list[kind].cost {
            Some(cost) => unit.spent = unit.trained * u64::from(cost),
            None => unit.destroyed = 0,
        }
    }
    let mut busy: Vec<_> = units
        .values()
        .filter(|u| kinds.list[u.kind].group != "building")
        .map(|u| (u.kills + u.lost, u.kind))
        .collect();
    busy.sort_by(|a, b| b.cmp(a));
    let square: Vec<usize> = busy.into_iter().take(SIDE).map(|(_, k)| k).collect();
    let kills = square
        .iter()
        .map(|&by| {
            square
                .iter()
                .map(|&victim| duels.get(&(by, victim)).copied().unwrap_or_default())
                .collect()
        })
        .collect();
    Balance {
        games: logs,
        units: units.into_values().collect(),
        square,
        kills,
    }
}

#[derive(Debug, Default, Serialize)]
pub(super) struct Manager {
    kind: usize,
    made: u64,
    lost: u64,
    lived: u64,
    /// Realms that had one, and the minutes they took to get their first, together.
    had: u64,
    first: u64,
    /// Those trained, and the realms that trained any.
    trained: u64,
    trainers: u64,
    orders: BTreeMap<String, u64>,
}

#[derive(Debug, Default, Serialize)]
pub(super) struct Managers {
    games: u32,
    realms: u32,
    kinds: Vec<Manager>,
}

pub(super) fn managers(games: &[(usize, &Game)], kinds: &mut Kinds) -> Managers {
    let mut found: BTreeMap<usize, Manager> = BTreeMap::new();
    let mut out = Managers::default();
    for &(_, game) in games {
        let Some(events) = &game.events else { continue };
        if game.from_minute > 0 {
            continue;
        }
        out.games += 1;
        out.realms += game.seats.len() as u32;
        for (key, seen) in &events.managers {
            let kind = kinds.of(key, game);
            let all = found.entry(kind).or_default();
            all.kind = kind;
            all.made += seen.made;
            all.lost += seen.lost;
            all.lived += seen.lived;
            all.had += seen.first.len() as u64;
            all.first += seen.first.iter().sum::<u64>();
            all.trained += seen.trained;
            all.trainers += seen.trainers;
            for (order, n) in &seen.orders {
                *all.orders.entry(super::kinds::words(order)).or_default() += n;
            }
        }
    }
    out.kinds = found.into_values().filter(|m| m.made > 0).collect();
    out
}

#[derive(Debug, Serialize)]
pub(super) struct Record {
    what: &'static str,
    value: u64,
    game: String,
    day: usize,
    map: String,
    civ: Option<String>,
    ai: Option<String>,
}

pub(super) fn records(games: &[(usize, &Game)], names: &BTreeMap<String, String>) -> Vec<Record> {
    let record = |what, value, day, game: &Game, seat: Option<usize>| {
        let seat = seat.and_then(|i| game.seats.get(i));
        Record {
            what,
            value,
            game: game.id.clone(),
            day,
            map: game.map.name.clone(),
            civ: seat.and_then(|s| s.civ.clone()),
            ai: seat.and_then(|s| names.get(&s.ai).cloned()),
        }
    };
    let army = games
        .iter()
        .flat_map(|&(day, g)| {
            g.seats
                .iter()
                .enumerate()
                .map(move |(i, s)| (s.army, day, g, i))
        })
        .max_by_key(|row| row.0)
        .map(|(n, day, game, seat)| record("Biggest army of one realm", n, day, game, Some(seat)));
    let hour = games
        .iter()
        .filter_map(|&(day, g)| Some((g.hour_kills?, day, g)))
        .max_by_key(|row| row.0)
        .map(|(n, day, game)| record("Most killed in one hour", n, day, game, None));
    let dead = games
        .iter()
        .map(|&(day, g)| (g.kills.last().copied().unwrap_or_default(), day, g))
        .max_by_key(|row| row.0)
        .map(|(n, day, game)| record("Most killed in one game", n, day, game, None));
    [army, hour, dead].into_iter().flatten().collect()
}
