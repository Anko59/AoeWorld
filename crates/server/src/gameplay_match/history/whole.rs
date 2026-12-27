//! What is kept of the whole match beside the realms' own series, for whoever
//! runs the server: true kills between realms, a record of every minute, who
//! holds the land, the fights, and what the machine did. The files lie in a
//! folder of the journal's root and are saved and loaded with it.
use super::index::{self, Reader};
use aoe_core::{DiplomaticStance, PlayerId};
use aoe_simulation::{EncounterStatistics, Fight, MinuteStatistics, RealmMinute};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

const FOLDER: &str = "match";

/// Killer, victim, units, and how many of them were aboard a ship.
pub(super) type Kills = (u16, u16, u64, u64);
pub(super) type Land = Vec<(u64, u16)>;
type Pacts = Vec<(PlayerId, PlayerId, DiplomaticStance)>;

pub(super) struct Writer {
    folder: PathBuf,
    /// The holders and the pacts written last: an unchanged minute is not
    /// written again.
    land: Option<Land>,
    pacts: Option<Pacts>,
}

impl Writer {
    pub(super) fn new(root: &Path) -> Self {
        Self {
            folder: root.join(FOLDER),
            land: None,
            pacts: None,
        }
    }

    fn append<T: Serialize>(&self, name: &str, tick: u64, value: &T) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        index::append(&self.folder.join(name), tick, value)
    }

    pub(super) fn kills(&self, tick: u64, rows: &[EncounterStatistics]) -> io::Result<()> {
        let mut kills = BTreeMap::<(u16, u16), (u64, u64)>::new();
        for row in rows {
            let sum = kills.entry((row.attacker.0, row.victim.0)).or_default();
            sum.0 += row.kills;
            sum.1 += row.cargo;
        }
        if kills.is_empty() {
            return Ok(());
        }
        let kills: Vec<Kills> = kills
            .into_iter()
            .map(|((killer, victim), (units, aboard))| (killer, victim, units, aboard))
            .collect();
        self.append("kills", tick, &kills)
    }

    pub(super) fn minute(&mut self, minute: MinuteStatistics) -> io::Result<()> {
        let MinuteStatistics {
            tick,
            realms,
            land,
            fights,
            pacts,
        } = minute;
        self.append("minutes", tick, &realms)?;
        if !fights.is_empty() {
            self.append("fights", tick, &fights)?;
        }
        let land: Land = land.into_iter().map(|(id, by)| (id, by.0)).collect();
        if self.land.as_ref() != Some(&land) {
            self.append("land", tick, &land)?;
            self.land = Some(land);
        }
        if self.pacts.as_ref() != Some(&pacts) {
            self.append("pacts", tick, &pacts)?;
            self.pacts = Some(pacts);
        }
        Ok(())
    }

    pub(super) fn machine(&self, tick: u64, line: &str) -> io::Result<()> {
        self.append("machine", tick, &line)
    }
}

pub(super) type Segments = [(PathBuf, u64)];

/// The rows of one series from `from` to `until`, saved parts of the match first,
/// with the number of the part each is in.
fn rows<T: DeserializeOwned>(
    segments: &Segments,
    name: &str,
    from: u64,
    until: u64,
) -> io::Result<Vec<(usize, u64, T)>> {
    let mut rows = Vec::new();
    for (part, (root, through)) in segments.iter().enumerate() {
        let Some(mut reader) = Reader::open(&root.join(FOLDER).join(name))? else {
            continue;
        };
        let first = reader.lower(from)?;
        let end = reader.lower(until.min(*through).saturating_add(1))?;
        for ordinal in first..end {
            rows.push((part, reader.tick(ordinal)?, reader.at(ordinal)?));
        }
    }
    Ok(rows)
}

/// How one realm fared against another.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Pair {
    pub units: u64,
    pub aboard: u64,
    /// Units killed in each step of the time asked for, the empty ones left out.
    pub steps: BTreeMap<u64, u64>,
}

/// Every killer with every victim. A step ends with the tick that begins the next.
pub(super) fn kills(
    segments: &Segments,
    from: u64,
    until: u64,
    step: Option<u64>,
) -> io::Result<BTreeMap<(u16, u16), Pair>> {
    let mut pairs = BTreeMap::<(u16, u16), Pair>::new();
    for (_, tick, row) in rows::<Vec<Kills>>(segments, "kills", from, until)? {
        for (killer, victim, units, aboard) in row {
            let pair = pairs.entry((killer, victim)).or_default();
            pair.units += units;
            pair.aboard += aboard;
            if let Some(step) = step {
                let step = tick.saturating_sub(1) / step.max(1);
                *pair.steps.entry(step).or_default() += units;
            }
        }
    }
    Ok(pairs)
}

/// Every realm's kills since the beginning, at each of `ticks` (in time order).
pub(super) fn kills_at(segments: &Segments, ticks: &[u64]) -> io::Result<BTreeMap<u16, Vec<u64>>> {
    let mut kills = BTreeMap::<u16, Vec<u64>>::new();
    let Some(&until) = ticks.last() else {
        return Ok(kills);
    };
    for (_, tick, row) in rows::<Vec<Kills>>(segments, "kills", 0, until)? {
        let from = ticks.partition_point(|at| *at < tick);
        for (killer, _, units, _) in row {
            let realm = kills.entry(killer).or_insert_with(|| vec![0; ticks.len()]);
            realm[from] += units;
        }
    }
    for realm in kills.values_mut() {
        let mut sum = 0;
        for at in realm {
            sum += *at;
            *at = sum;
        }
    }
    Ok(kills)
}

/// At most `points` records: neighbours are joined, the later one's state with
/// the losses of both.
pub(super) fn minutes(
    segments: &Segments,
    from: u64,
    until: u64,
    points: usize,
) -> io::Result<Vec<(u64, Vec<RealmMinute>)>> {
    let all = rows::<Vec<RealmMinute>>(segments, "minutes", from, until)?;
    let stride = all.len().div_ceil(points.max(1)).max(1);
    let mut joined: Vec<(u64, Vec<RealmMinute>)> = Vec::new();
    for (at, (_, tick, mut realms)) in all.into_iter().enumerate() {
        if at % stride == 0 {
            joined.push((tick, realms));
            continue;
        }
        let Some(last) = joined.last_mut() else {
            continue;
        };
        for realm in &mut realms {
            if let Some(old) = last.1.iter().find(|old| old.player == realm.player) {
                realm.value_lost += old.value_lost;
                realm.value_destroyed += old.value_destroyed;
            }
        }
        *last = (tick, realms);
    }
    Ok(joined)
}

/// Every change of a province's holder, in time order; `None` when nobody holds it.
/// Who held a province before `from` is told as a change at `from`.
pub(super) fn land(
    segments: &Segments,
    from: u64,
    until: u64,
) -> io::Result<Vec<(u64, u64, Option<u16>)>> {
    let mut held = BTreeMap::<u64, u16>::new();
    let mut changes = Vec::new();
    for (_, tick, row) in rows::<Land>(segments, "land", 0, until)? {
        let next: BTreeMap<u64, u16> = row.into_iter().collect();
        let left = held.keys().filter(|province| !next.contains_key(*province));
        changes.extend(left.map(|&province| (tick, province, None)));
        for (&province, &by) in &next {
            if held.get(&province) != Some(&by) {
                changes.push((tick, province, Some(by)));
            }
        }
        held = next;
    }
    let later = changes.partition_point(|(tick, _, _)| *tick < from);
    let holders: BTreeMap<u64, Option<u16>> = changes
        .drain(..later)
        .map(|(_, province, by)| (province, by))
        .collect();
    let holders = holders.into_iter().filter(|(_, by)| by.is_some());
    let mut told: Vec<_> = holders.map(|(province, by)| (from, province, by)).collect();
    told.append(&mut changes);
    Ok(told)
}

/// When, between whom, what, and whether the first record already held it.
type News = (u64, PlayerId, PlayerId, DiplomaticStance, bool);

/// Every new pact and declared war, in time order.
pub(super) fn pacts(segments: &Segments, until: u64) -> io::Result<Vec<News>> {
    let mut held: Option<BTreeMap<(PlayerId, PlayerId), DiplomaticStance>> = None;
    let mut news = Vec::new();
    for (_, tick, row) in rows::<Pacts>(segments, "pacts", 0, until)? {
        let next: BTreeMap<_, _> = row.into_iter().map(|(a, b, pact)| ((a, b), pact)).collect();
        let known = |pair| held.as_ref().and_then(|held| held.get(pair));
        let new = next
            .iter()
            .filter(|(pair, pact)| known(*pair) != Some(*pact));
        news.extend(new.map(|(&(a, b), &pact)| (tick, a, b, pact, held.is_none())));
        held = Some(next);
    }
    Ok(news)
}

/// Every fight with a death in the time, as it was told last.
pub(super) fn fights(segments: &Segments, from: u64, until: u64) -> io::Result<Vec<Fight>> {
    let mut last = BTreeMap::<(usize, u64, u32), Fight>::new();
    for (part, _, row) in rows::<Vec<Fight>>(segments, "fights", from, until)? {
        for fight in row {
            last.insert((part, fight.from, fight.number), fight);
        }
    }
    Ok(last.into_values().collect())
}

pub(super) fn machine(
    segments: &Segments,
    from: u64,
    until: u64,
) -> io::Result<Vec<(u64, String)>> {
    Ok(rows::<String>(segments, "machine", from, until)?
        .into_iter()
        .map(|(_, tick, line)| (tick, line))
        .collect())
}
