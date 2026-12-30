//! The animals on the map follow the numbers: they wake when somebody comes
//! near, fold back after a while alone, and are born, move and die with them.
use super::{Change, RANGE_TILES, RangeId, Ranges, range_of};
use crate::GameWorld;
use crate::game_world::wildlife::{AnimalTask, CELL_TILES, cell, cell_of, unit_key};
use aoe_core::{AnimalKind, AnimalRole, EntityId, TileCoord, TileRect, WorldPosition};
use std::collections::{BTreeMap, BTreeSet};

/// Alone this long, a range folds its animals back into numbers.
const SLEEP_SECONDS: u64 = 300;
/// How far from its anchor a herd stands.
const HERD_SPREAD: i32 = 5;

impl GameWorld {
    pub(crate) fn advance_wildlife_ranges(&mut self) {
        let hz = u64::from(self.config.tick_hz);
        if self.tick.0 % hz == 1 % hz {
            self.visit_ranges();
        }
        if self.tick.0 != 0 && self.tick.0.is_multiple_of(60 * hz) {
            let buildings = self.note_land_use();
            let changes = self.wildlife.ranges.step();
            if !changes.is_empty() {
                self.wildlife.revision += 1;
            }
            for change in changes {
                self.follow_change(change);
            }
            self.fill_awake_ranges();
            self.keep_clear_of(&buildings);
        }
    }

    /// Wakes the ranges at and beside every unit, human view and hunt.
    fn visit_ranges(&mut self) {
        const CELLS: i32 = RANGE_TILES / CELL_TILES;
        // Sorted sets: the order of the hash map does not reach the state.
        let mut centres: BTreeSet<RangeId> = self
            .wildlife
            .unit_cells
            .keys()
            .map(|&key| {
                let (x, y) = (key as u32 as i32, (key >> 32) as u32 as i32);
                (x.div_euclid(CELLS), y.div_euclid(CELLS))
            })
            .collect();
        for region in self.watched_regions() {
            let (from, to) = (range_of(region.min), range_of(region.max));
            for y in from.1..=to.1 {
                centres.extend((from.0..=to.0).map(|x| (x, y)));
            }
        }
        for job in self.wildlife.hunts.values() {
            if let Some(animal) = self.wildlife.animals.get(&job.animal) {
                centres.insert(range_of(animal.home.tile_floor()));
            }
        }
        let width = self.config.width_tiles.div_euclid(RANGE_TILES);
        let height = self.config.height_tiles.div_euclid(RANGE_TILES);
        let mut near = BTreeSet::new();
        for (x, y) in centres {
            for y in (y - 1).max(0)..=(y + 1).min(height) {
                near.extend(((x - 1).max(0)..=(x + 1).min(width)).map(|x| (x, y)));
            }
        }
        let land = self.has_wild_land();
        let now = self.tick.0;
        for id in near {
            if self.wildlife.ranges.want(id, now, land) {
                self.wake_range(id);
            }
        }
        let alone = now.saturating_sub(SLEEP_SECONDS * u64::from(self.config.tick_hz));
        for id in self.wildlife.ranges.idle_since(alone) {
            self.fold_range(id);
        }
    }

    fn wake_range(&mut self, id: RangeId) {
        let Some(range) = self.wildlife.ranges.get(id) else {
            return;
        };
        if !range.seeded && self.has_wild_land() {
            self.seed_range(id);
        }
        let Some(range) = self.wildlife.ranges.get(id) else {
            return;
        };
        let stocks: Vec<_> = range
            .stocks
            .iter()
            .map(|(&kind, stock)| (kind, stock.alive))
            .collect();
        for (kind, alive) in stocks {
            let present = self.members_of(id, kind).len() as u32;
            self.spawn_wild(id, kind, alive.saturating_sub(present), false);
        }
        self.wildlife.ranges.set_awake(id, true);
    }

    /// Folds a range only while all its animals are at rest and unwatched; one
    /// that is not keeps the range awake for another look. Carcasses are not
    /// listed, so their food stays.
    fn fold_range(&mut self, id: RangeId) {
        let members: Vec<_> = self
            .wildlife
            .members
            .get(&id)
            .map(|ids| ids.iter().copied().collect())
            .unwrap_or_default();
        if !members.iter().all(|&animal| self.may_vanish(animal)) {
            return;
        }
        for animal in members {
            self.remove_animal(animal);
        }
        self.wildlife.ranges.set_awake(id, false);
    }

    /// Whole, idle, not hunted and in nobody's sight.
    fn may_vanish(&self, id: EntityId) -> bool {
        let Some(a) = self.animal(id) else {
            return true;
        };
        a.hp == a.kind.rules().hp
            && a.task == AnimalTask::Idle
            && !a.moving
            && a.target.is_none()
            && self.unnoticed(a.position)
            && self.wildlife.hunts.values().all(|job| job.animal != id)
    }

    fn remove_animal(&mut self, id: EntityId) {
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

    /// No unit stands in the cells around `at`, so nothing is seen to jump.
    pub(super) fn out_of_sight(&self, at: WorldPosition) -> bool {
        let (cx, cy) = cell(at);
        (cy - 1..=cy + 1).all(|y| {
            (cx - 1..=cx + 1).all(|x| {
                self.wildlife
                    .unit_cells
                    .get(&unit_key((x, y)))
                    .is_none_or(|bucket| bucket.units.len() == bucket.dead)
            })
        })
    }

    /// Puts `number` of a range's animals round its anchor, or elsewhere in
    /// the range when that ground is taken. One that finds none stays a number.
    /// `unseen`: nobody may see it appear.
    fn spawn_wild(&mut self, id: RangeId, kind: AnimalKind, number: u32, unseen: bool) {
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
                !self.living_animal_at(tile)
                    && self.tile_free(tile)
                    && self.herd_place(tile).is_some_and(|at| {
                        (!unseen || self.unnoticed(at)) && self.spawn_herd_recruit(kind, at).is_ok()
                    })
            });
        }
    }

    /// No unit near and no person's view on `at`.
    pub(super) fn unnoticed(&self, at: WorldPosition) -> bool {
        let tile = at.tile_floor();
        self.out_of_sight(at)
            && !self.watched_rect(TileRect::new(tile, TileCoord::new(tile.x + 1, tile.y + 1)))
    }

    /// Births, newcomers and those that found no ground before.
    fn fill_awake_ranges(&mut self) {
        for (id, kind, alive) in self.wildlife.ranges.awake_stocks() {
            let present = self.members_of(id, kind).len() as u32;
            if kind.role() != AnimalRole::Herdable && alive > present {
                self.spawn_wild(id, kind, alive - present, true);
            }
        }
    }

    /// Takes up to `number` unwatched animals off the map.
    fn remove_unseen(&mut self, id: RangeId, kind: AnimalKind, number: u32) -> u32 {
        let found: Vec<_> = self
            .members_of(id, kind)
            .into_iter()
            .filter(|&a| self.may_vanish(a))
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

    fn follow_change(&mut self, change: Change) {
        match change {
            Change::Born => {}
            Change::Moved(from, to, kind, number) => {
                let mut moved = number;
                if self.awake(from) {
                    moved = self.remove_unseen(from, kind, number);
                    self.wildlife
                        .ranges
                        .take_back(from, to, kind, number - moved);
                }
            }
            Change::Surplus(id, kind, number) => {
                for _ in 0..self.remove_unseen(id, kind, number) {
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
