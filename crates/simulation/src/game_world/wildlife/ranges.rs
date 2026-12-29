//! Wildlife as numbers: what lives in each fixed square of land, how it comes
//! back and how it spreads. All integers, stepped once a game minute in range
//! order, so it does not depend on the number of workers.
use super::AnimalKind;
use aoe_core::{AnimalRole, TileCoord};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;

pub(super) const RANGE_TILES: i32 = 64;
const WHOLE: u64 = 1_000_000;
/// Growth per game minute of the logistic curve: ln 81 / 180, so a tenth
/// comes back to nine tenths in three game hours.
const RATE: u64 = 24_412;
/// The fewest that breed, that a crowded range keeps and that move at once.
const REMNANT: u32 = 2;
const PREY_PER_PREDATOR: u32 = 8;

pub(super) type RangeId = (i32, i32);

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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Stock {
    pub alive: u32,
    /// The number on the first tick, never passed.
    pub first: u32,
    /// Millionths of the next birth.
    pub fraction: u64,
    /// Where the animals stand when the range wakes.
    pub anchor: TileCoord,
}

#[derive(Clone, Debug)]
pub(super) struct Range {
    pub stocks: BTreeMap<AnimalKind, Stock>,
    /// The share of the land no building, field or road takes, in thousandths.
    pub free_permille: u16,
    /// A person or a hunt can meet its animals: none may vanish.
    pub awake: bool,
}

impl Default for Range {
    fn default() -> Self {
        Self {
            stocks: BTreeMap::new(),
            free_permille: 1000,
            awake: false,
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
        let land = (u64::from(stock.first) * u64::from(range.free_permille) / 1000) as u32;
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
    pub fn step(&mut self) {
        let due: Vec<_> = self.due.iter().copied().collect();
        for id in due {
            let kinds: Vec<_> = self.ranges[&id].stocks.keys().copied().collect();
            let mut settled = true;
            for kind in kinds {
                // Livestock neither breeds nor wanders off.
                if kind.role() != AnimalRole::Herdable {
                    self.step_stock(id, kind);
                    settled &= self.ranges[&id].stocks[&kind].alive == self.capacity(id, kind);
                }
            }
            if settled {
                self.due.remove(&id);
            }
        }
    }

    fn step_stock(&mut self, id: RangeId, kind: AnimalKind) {
        let stock = self.ranges[&id].stocks[&kind];
        let capacity = self.capacity(id, kind);
        if stock.alive > capacity {
            self.leave(id, kind, capacity.max(REMNANT.min(stock.first)));
        } else if stock.alive == 0 {
            if capacity >= REMNANT {
                self.arrive(id, kind);
            }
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
    fn leave(&mut self, id: RangeId, kind: AnimalKind, keep: u32) {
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
                self.changed(at);
            }
        }
        if !self.ranges[&id].awake && surplus > 0 {
            self.shift(id, kind, 0, surplus);
            self.changed(id);
        }
    }

    /// Two come from a neighbour more than half full that can spare them.
    fn arrive(&mut self, id: RangeId, kind: AnimalKind) {
        let donor = neighbours(id).into_iter().find(|&at| {
            self.stock(at, kind).is_some_and(|stock| {
                stock.alive >= 2 * REMNANT && stock.alive * 2 > self.capacity(at, kind)
            })
        });
        if let Some(donor) = donor {
            self.shift(donor, kind, 0, REMNANT);
            self.shift(id, kind, REMNANT, 0);
            self.changed(donor);
        }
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
            hash.update(&[u8::from(range.awake)]);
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
