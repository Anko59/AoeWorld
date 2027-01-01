//! The animals on the map follow the numbers: they are born, move and die
//! with them.
use super::land::Settled;
use super::{Change, RANGE_TILES, RangeId, Ranges, range_of};
use crate::GameWorld;
use crate::game_world::wildlife::{cell, cell_of};
use aoe_core::{AnimalKind, AnimalRole, EntityId, TileCoord};
use std::collections::{BTreeMap, BTreeSet};

/// How far from its anchor a herd stands.
const HERD_SPREAD: i32 = 5;

impl GameWorld {
    pub(super) fn remove_animal(&mut self, id: EntityId) {
        if let Some(animal) = self.animal(id) {
            let key = cell(animal.position);
            self.drop_animal(id, key);
        }
    }

    fn members_of(&self, id: RangeId, kind: AnimalKind) -> Vec<EntityId> {
        self.wildlife.members.get(&id).map_or_else(Vec::new, |ids| {
            ids.iter()
                .copied()
                .filter(|&a| self.animal(a).is_some_and(|a| a.kind == kind))
                .collect()
        })
    }

    /// Puts `number` of a range's animals round its anchor, or elsewhere in
    /// the range when that ground is taken. One that finds none stays a number.
    /// `unseen`: nobody may see it appear.
    fn spawn_wild(
        &mut self,
        id: RangeId,
        kind: AnimalKind,
        number: u32,
        settled: &Settled,
        unseen: bool,
    ) {
        let Some(anchor) = self.wildlife.ranges.stock(id, kind).map(|s| s.anchor) else {
            return;
        };
        let origin = TileCoord::new(id.0 * RANGE_TILES, id.1 * RANGE_TILES);
        let inside = |v: i32, from: i32| v.clamp(from, from + RANGE_TILES - 1);
        let present = self.members_of(id, kind).len() as u64;
        for index in present..present + u64::from(number) {
            let _placed = (0..16_u64).any(|attempt| {
                let spread = if attempt < 8 {
                    HERD_SPREAD
                } else {
                    RANGE_TILES / 2
                };
                let width = (2 * spread + 1) as u64;
                let domain = 4000 + (kind as u64) * 8192 + index * 16 + attempt;
                let roll = self.start_roll(anchor, domain);
                let tile = TileCoord::new(
                    inside(anchor.x + (roll % width) as i32 - spread, origin.x),
                    inside(anchor.y + ((roll >> 32) % width) as i32 - spread, origin.y),
                );
                !super::land::near_building(settled, tile)
                    && !self.living_animal_at(tile)
                    && self.tile_free(tile)
                    && (kind.role() != AnimalRole::Predator || self.far_from_villages(tile, kind))
                    && self.herd_place(tile).is_some_and(|at| {
                        (!unseen || self.unnoticed(at)) && self.spawn_herd_recruit(kind, at).is_ok()
                    })
            });
        }
    }

    /// Puts on the map what the numbers of a square have and the map lacks.
    pub(super) fn spawn_missing(&mut self, id: RangeId, settled: &Settled, unseen: bool) {
        for (kind, alive) in self.wildlife.ranges.living(id) {
            let present = self.members_of(id, kind).len() as u32;
            if kind.role() != AnimalRole::Herdable && alive > present {
                self.spawn_wild(id, kind, alive - present, settled, unseen);
            }
        }
    }

    /// Births, newcomers and those that found no ground before.
    pub(super) fn fill_awake_ranges(&mut self, due: &[RangeId], settled: &Settled) {
        for &id in due {
            if self.awake(id) {
                self.spawn_missing(id, settled, true);
            }
        }
    }

    /// Takes up to `number` unwatched animals off the map.
    fn remove_unseen(
        &mut self,
        id: RangeId,
        kind: AnimalKind,
        number: u32,
        hunted: &BTreeSet<EntityId>,
    ) -> u32 {
        let found: Vec<_> = self
            .members_of(id, kind)
            .into_iter()
            .filter(|&a| self.may_vanish(a, hunted))
            .take(number as usize)
            .collect();
        let removed = found.len() as u32;
        for animal in found {
            self.remove_animal(animal);
        }
        removed
    }

    fn awake(&self, id: RangeId) -> bool {
        self.wildlife.ranges.get(id).is_some_and(|r| r.awake)
    }

    pub(super) fn follow_change(&mut self, change: Change, hunted: &BTreeSet<EntityId>) {
        match change {
            Change::StockChanged => {}
            Change::Moved(from, to, kind, number) => {
                if self.awake(from) {
                    let moved = self.remove_unseen(from, kind, number, hunted);
                    self.wildlife
                        .ranges
                        .take_back(from, to, kind, number - moved);
                }
            }
            Change::Surplus(id, kind, number) => {
                for _ in 0..self.remove_unseen(id, kind, number, hunted) {
                    self.wildlife.ranges.take(id, kind);
                }
            }
        }
    }

    /// Counts animals that were not yet in the numbers: village kits, placed
    /// animals and those of an older save.
    pub(crate) fn count_wildlife(&mut self, members: &[EntityId]) {
        let mut newcomers: BTreeMap<RangeId, Vec<(AnimalKind, TileCoord)>> = BTreeMap::new();
        for &member in members {
            let Some(animal) = self.wildlife.animals.get(&member) else {
                continue;
            };
            let kind = animal.state.kind;
            if kind.role() == AnimalRole::Herdable || animal.state.hp == 0 {
                continue;
            }
            let tile = animal.home.tile_floor();
            newcomers
                .entry(range_of(tile))
                .or_default()
                .push((kind, tile));
        }
        for (id, joined) in newcomers {
            let known = self.wildlife.ranges.get(id).is_some();
            if self.wildlife.ranges.get(id).is_some_and(|r| r.seeded) {
                self.wildlife.ranges.make_room(id, joined.len() as u32);
            }
            for (kind, tile) in joined {
                self.wildlife.ranges.settle(kind, 1, tile);
            }
            if !known {
                self.wildlife.ranges.set_awake(id, true);
            }
            self.wildlife.ranges.want(id, self.tick.0, false);
            self.wildlife.revision += 1;
        }
    }

    pub(crate) fn restore_ranges(&mut self, records: &[(RangeId, super::Range)]) {
        self.wildlife.ranges = Ranges::restore(records);
        // A save from before the ranges holds only animals.
        if records.is_empty() {
            let animals: Vec<_> = self.wildlife.animals.keys().copied().collect();
            self.count_wildlife(&animals);
        }
    }

    pub(crate) fn range_records(&self) -> Vec<(RangeId, super::Range)> {
        self.wildlife.ranges.records()
    }

    /// Lists a living wild animal under the range of its home.
    pub(crate) fn list_animal(&mut self, id: EntityId) {
        let Some(animal) = self.wildlife.animals.get(&id) else {
            return;
        };
        if animal.state.kind.role() != AnimalRole::Herdable {
            let range = range_of(animal.home.tile_floor());
            self.wildlife.members.entry(range).or_default().insert(id);
        }
    }

    pub(crate) fn unlist_animal(&mut self, id: EntityId) -> Option<(RangeId, AnimalKind)> {
        let animal = self.wildlife.animals.get(&id)?;
        let kind = animal.state.kind;
        let range = range_of(animal.home.tile_floor());
        let ids = self.wildlife.members.get_mut(&range)?;
        if !ids.remove(&id) {
            return None;
        }
        if ids.is_empty() {
            self.wildlife.members.remove(&range);
        }
        Some((range, kind))
    }

    /// A death comes off the numbers.
    pub(crate) fn wild_lost(&mut self, id: EntityId) {
        if let Some((range, kind)) = self.unlist_animal(id) {
            self.wildlife.ranges.take(range, kind);
        }
    }

    pub(crate) fn living_animal_at(&self, tile: TileCoord) -> bool {
        self.wildlife.cells.get(&cell_of(tile)).is_some_and(|ids| {
            ids.iter()
                .filter_map(|&id| self.animal(id))
                .any(|a| a.hp > 0 && a.position.tile_floor() == tile)
        })
    }
}
