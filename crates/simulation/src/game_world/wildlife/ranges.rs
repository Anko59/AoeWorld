//! Wildlife as numbers: what lives in each fixed square of land, how it comes
//! back and how it spreads. All integers, stepped once a game minute in range
//! order, so it does not depend on the number of workers.
use super::AnimalKind;
use aoe_core::{AnimalRole, TileCoord};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod land;
mod seed;
#[cfg(test)]
mod tests;
mod world;

pub(super) const RANGE_TILES: i32 = 64;
const WHOLE: u64 = 1_000_000;
/// Growth per game minute of the logistic curve: ln 81 / 180, so a tenth
/// comes back to nine tenths in three game hours.
const RATE: u64 = 24_412;
/// The fewest that breed and that a crowded range keeps.
const REMNANT: u32 = 2;
const PREY_PER_PREDATOR: u32 = 8;

pub(crate) type RangeId = (i32, i32);

pub(super) fn range_of(tile: TileCoord) -> RangeId {
    (
        tile.x.div_euclid(RANGE_TILES),
        tile.y.div_euclid(RANGE_TILES),
    )
}

fn neighbours((x, y): RangeId) -> [RangeId; 4] {
    [(x, y - 1), (x - 1, y), (x + 1, y), (x, y + 1)]
}

fn rate(kind: AnimalKind) -> u64 {
    use AnimalKind as K;
    match kind {
        K::Elephant
        | K::AsianElephant
        | K::Rhinoceros
        | K::BlackBear
        | K::BrownBear
        | K::PolarBear => RATE / 2,
        K::HareA
        | K::HareB
        | K::ArcticHare
        | K::Pheasant
        | K::Peacock
        | K::WildChickenA
        | K::WildChickenB
        | K::WildChickenC => RATE * 2,
        _ => RATE,
    }
}

/// What a step did to the numbers, for the animals on the map to follow.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Change {
    /// The numbers grew; awake ranges put the newcomers on the map.
    Born,
    Moved(RangeId, RangeId, AnimalKind, u32),
    /// More than an awake range holds, with nowhere to go: still counted.
    Surplus(RangeId, AnimalKind, u32),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Stock {
    pub alive: u32,
    /// The number on the first tick, never passed.
    pub first: u32,
    /// Millionths of the next birth.
    pub fraction: u64,
    /// Where the animals stand when the range wakes.
    pub anchor: TileCoord,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Range {
    pub stocks: BTreeMap<AnimalKind, Stock>,
    /// The share of the land no building, field or road takes, in thousandths.
    pub free_permille: u16,
    /// Its animals are on the map; otherwise they are only these numbers.
    pub awake: bool,
    /// The wild numbers of its land have been added.
    pub seeded: bool,
    /// The last tick somebody was near.
    pub seen: u64,
}

impl Default for Range {
    fn default() -> Self {
        Self {
            stocks: BTreeMap::new(),
            free_permille: 1000,
            awake: false,
            seeded: false,
            seen: 0,
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Ranges {
    ranges: BTreeMap<RangeId, Range>,
    /// Ranges where a step can change something.
    due: BTreeSet<RangeId>,
}

impl Ranges {
    /// Animals of the first tick: they raise the number never passed.
    pub fn settle(&mut self, kind: AnimalKind, number: u32, anchor: TileCoord) {
        let id = range_of(anchor);
        let stock = self
            .ranges
            .entry(id)
            .or_default()
            .stocks
            .entry(kind)
            .or_insert(Stock {
                alive: 0,
                first: 0,
                fraction: 0,
                anchor,
            });
        stock.alive += number;
        stock.first += number;
        self.changed(range_of(anchor));
    }

    pub fn get(&self, id: RangeId) -> Option<&Range> {
        self.ranges.get(&id)
    }

    pub fn ids(&self) -> impl Iterator<Item = RangeId> + '_ {
        self.ranges.keys().copied()
    }

    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// Somebody is near `id` at `tick`; `land` says its wild numbers can be
    /// read. True when the range must wake for them.
    pub fn want(&mut self, id: RangeId, tick: u64, land: bool) -> bool {
        if !land && !self.ranges.contains_key(&id) {
            return false;
        }
        let range = self.ranges.entry(id).or_default();
        range.seen = tick;
        !range.awake || (land && !range.seeded)
    }

    /// Awake ranges nobody has been near since before `tick`.
    pub fn idle_since(&self, tick: u64) -> Vec<RangeId> {
        self.ranges
            .iter()
            .filter(|(_, range)| range.awake && range.seen < tick)
            .map(|(&id, _)| id)
            .collect()
    }

    pub fn set_seeded(&mut self, id: RangeId) {
        self.ranges.entry(id).or_default().seeded = true;
        self.changed(id);
    }

    /// Newcomers are about to join a seeded range: as many of those living
    /// there give way.
    pub fn make_room(&mut self, id: RangeId, number: u32) {
        let Some(range) = self.ranges.get_mut(&id) else {
            return;
        };
        for _ in 0..number {
            let largest = range
                .stocks
                .values_mut()
                .filter(|stock| stock.first > 0)
                .max_by_key(|stock| stock.first);
            if let Some(stock) = largest {
                stock.first -= 1;
            }
        }
        self.changed(id);
    }

    pub fn set_anchor(&mut self, id: RangeId, kind: AnimalKind, anchor: TileCoord) {
        if let Some(stock) = self
            .ranges
            .get_mut(&id)
            .and_then(|range| range.stocks.get_mut(&kind))
        {
            stock.anchor = anchor;
        }
    }

    /// Moved animals that could not leave go back.
    pub fn take_back(&mut self, from: RangeId, to: RangeId, kind: AnimalKind, number: u32) {
        self.shift(to, kind, 0, number);
        self.shift(from, kind, number, 0);
        self.changed(from);
        self.changed(to);
    }

    pub fn records(&self) -> Vec<(RangeId, Range)> {
        self.ranges
            .iter()
            .map(|(&id, range)| (id, range.clone()))
            .collect()
    }

    pub fn restore(records: &[(RangeId, Range)]) -> Self {
        let mut ranges = Self::default();
        for (id, range) in records {
            // A settled range drops out again at its first step.
            ranges.due.insert(*id);
            ranges.ranges.insert(*id, range.clone());
        }
        ranges
    }

    pub fn storage_bytes(&self) -> usize {
        let stocks: usize = self.ranges.values().map(|range| range.stocks.len()).sum();
        self.ranges.len() * std::mem::size_of::<(RangeId, Range)>()
            + stocks * std::mem::size_of::<(AnimalKind, Stock)>()
            + self.due.len() * std::mem::size_of::<RangeId>()
    }

    pub fn stock(&self, id: RangeId, kind: AnimalKind) -> Option<&Stock> {
        self.ranges.get(&id)?.stocks.get(&kind)
    }

    /// One animal of `kind` died or was taken. False when none is left.
    pub fn take(&mut self, id: RangeId, kind: AnimalKind) -> bool {
        let Some(stock) = self
            .ranges
            .get_mut(&id)
            .and_then(|range| range.stocks.get_mut(&kind))
            .filter(|stock| stock.alive > 0)
        else {
            return false;
        };
        stock.alive -= 1;
        self.changed(id);
        true
    }

    /// One animal of `kind` never was: it leaves the first number too.
    pub fn forget(&mut self, id: RangeId, kind: AnimalKind) {
        if self.take(id, kind)
            && let Some(stock) = self
                .ranges
                .get_mut(&id)
                .and_then(|range| range.stocks.get_mut(&kind))
        {
            stock.first = stock.first.saturating_sub(1);
        }
    }

    pub fn set_land(&mut self, id: RangeId, free_permille: u16) {
        if let Some(range) = self.ranges.get_mut(&id)
            && range.free_permille != free_permille
        {
            range.free_permille = free_permille.min(1000);
            self.changed(id);
        }
    }

    pub fn set_awake(&mut self, id: RangeId, awake: bool) {
        if let Some(range) = self.ranges.get_mut(&id) {
            range.awake = awake;
        }
    }

    /// Prey lost here or land taken here also moves what the neighbours hold.
    fn changed(&mut self, id: RangeId) {
        for at in neighbours(id).into_iter().chain([id]) {
            if self.ranges.contains_key(&at) {
                self.due.insert(at);
            }
        }
    }

    /// The most of `kind` the range holds now.
    pub fn capacity(&self, id: RangeId, kind: AnimalKind) -> u32 {
        let Some(range) = self.ranges.get(&id) else {
            return 0;
        };
        let Some(stock) = range.stocks.get(&kind) else {
            return 0;
        };
        // Rounded up: one house does not drive an animal away.
        let land = (u64::from(stock.first) * u64::from(range.free_permille)).div_ceil(1000) as u32;
        if kind.role() != AnimalRole::Predator {
            return land;
        }
        let prey: u32 = neighbours(id)
            .into_iter()
            .chain([id])
            .filter_map(|at| self.ranges.get(&at))
            .flat_map(|range| &range.stocks)
            .filter(|(kind, _)| matches!(kind.role(), AnimalRole::Prey | AnimalRole::Quarry))
            .map(|(_, stock)| stock.alive)
            .sum();
        land.min(prey / PREY_PER_PREDATOR)
    }

    /// One game minute.
    pub fn step(&mut self) -> Vec<Change> {
        let mut changes = Vec::new();
        let due: Vec<_> = self.due.iter().copied().collect();
        for id in due {
            let kinds: Vec<_> = self.ranges[&id].stocks.keys().copied().collect();
            // Livestock neither breeds nor wanders off.
            let wild = |kind: &AnimalKind| kind.role() != AnimalRole::Herdable;
            for &kind in kinds.iter().filter(|kind| wild(kind)) {
                self.step_stock(id, kind, &mut changes);
            }
            // Judged after all kinds: a prey birth moves what the predators may be.
            let settled = kinds
                .iter()
                .filter(|kind| wild(kind))
                .all(|&kind| self.ranges[&id].stocks[&kind].alive == self.capacity(id, kind));
            if settled {
                self.due.remove(&id);
            }
        }
        changes
    }

    fn step_stock(&mut self, id: RangeId, kind: AnimalKind, changes: &mut Vec<Change>) {
        let stock = self.ranges[&id].stocks[&kind];
        let capacity = self.capacity(id, kind);
        if stock.alive > capacity {
            self.leave(id, kind, capacity.max(REMNANT.min(stock.first)), changes);
        } else if stock.alive < REMNANT.min(capacity) {
            self.draw_in(id, kind, changes);
        } else if stock.alive >= REMNANT && stock.alive < capacity {
            let growth = rate(kind) * u64::from(stock.alive) * u64::from(capacity - stock.alive)
                / u64::from(stock.first);
            let total = stock.fraction + growth;
            let born = (total / WHOLE).min(u64::from(capacity - stock.alive)) as u32;
            if let Some(stock) = self
                .ranges
                .get_mut(&id)
                .and_then(|range| range.stocks.get_mut(&kind))
            {
                stock.alive += born;
                stock.fraction = if stock.alive == capacity {
                    0
                } else {
                    total % WHOLE
                };
            }
            if born > 0 {
                changes.push(Change::Born);
                self.changed(id);
            }
        }
    }

    /// Animals that walk in or out of a range.
    fn shift(&mut self, id: RangeId, kind: AnimalKind, arrived: u32, left: u32) {
        if let Some(stock) = self
            .ranges
            .get_mut(&id)
            .and_then(|range| range.stocks.get_mut(&kind))
        {
            stock.alive = (stock.alive + arrived).saturating_sub(left);
        }
    }

    /// Surplus walks to neighbours with room; unseen, the rest is gone.
    fn leave(&mut self, id: RangeId, kind: AnimalKind, keep: u32, changes: &mut Vec<Change>) {
        let mut surplus = self.ranges[&id].stocks[&kind].alive.saturating_sub(keep);
        if surplus == 0 {
            return;
        }
        for at in neighbours(id) {
            let Some(stock) = self.stock(at, kind) else {
                continue;
            };
            let room = self.capacity(at, kind).saturating_sub(stock.alive);
            let moved = room.min(surplus);
            if moved > 0 {
                self.shift(at, kind, moved, 0);
                self.shift(id, kind, 0, moved);
                surplus -= moved;
                changes.push(Change::Moved(id, at, kind, moved));
                self.changed(at);
            }
        }
        if surplus == 0 {
            return;
        }
        if self.ranges[&id].awake {
            changes.push(Change::Surplus(id, kind, surplus));
        } else {
            self.shift(id, kind, 0, surplus);
            self.changed(id);
        }
    }

    /// Too few to breed: now and then one walks in from a neighbour with a
    /// pair and more than half of what it holds. The newcomer is one of its
    /// young, so the neighbour keeps its own and even small herds spread.
    fn draw_in(&mut self, id: RangeId, kind: AnimalKind, changes: &mut Vec<Change>) {
        let living = neighbours(id).into_iter().any(|at| {
            self.stock(at, kind).is_some_and(|stock| {
                stock.alive >= REMNANT && stock.alive * 2 > self.capacity(at, kind)
            })
        });
        let Some(stock) = self
            .ranges
            .get_mut(&id)
            .and_then(|range| range.stocks.get_mut(&kind))
            .filter(|_| living)
        else {
            return;
        };
        stock.fraction += rate(kind);
        if stock.fraction >= WHOLE {
            stock.fraction -= WHOLE;
            stock.alive += 1;
            changes.push(Change::Born);
            self.changed(id);
        }
    }

    /// What every awake range should have on the map.
    pub fn awake_stocks(&self) -> Vec<(RangeId, AnimalKind, u32)> {
        self.ranges
            .iter()
            .filter(|(_, range)| range.awake)
            .flat_map(|(&id, range)| {
                range
                    .stocks
                    .iter()
                    .map(move |(&kind, stock)| (id, kind, stock.alive))
            })
            .collect()
    }

    pub fn update_hash(&self, hash: &mut blake3::Hasher) {
        if self.ranges.is_empty() {
            return;
        }
        hash.update(b"wildlife ranges\0");
        hash.update(&(self.ranges.len() as u64).to_le_bytes());
        for (&(x, y), range) in &self.ranges {
            hash.update(&x.to_le_bytes());
            hash.update(&y.to_le_bytes());
            hash.update(&range.free_permille.to_le_bytes());
            hash.update(&[u8::from(range.awake), u8::from(range.seeded)]);
            hash.update(&range.seen.to_le_bytes());
            hash.update(&(range.stocks.len() as u16).to_le_bytes());
            for (&kind, stock) in &range.stocks {
                hash.update(&[kind as u8]);
                for number in [stock.alive, stock.first] {
                    hash.update(&number.to_le_bytes());
                }
                hash.update(&stock.fraction.to_le_bytes());
                hash.update(&stock.anchor.x.to_le_bytes());
                hash.update(&stock.anchor.y.to_le_bytes());
            }
        }
    }
}
