//! Which squares have their animals on the map, and when each square has its
//! turn. A square's turn follows from its number and the tick alone, so a
//! loaded game goes on like the one that saved it and no tick does them all.
use super::{RANGE_TILES, RangeId, range_of};
use crate::game_world::wildlife::{CELL_TILES, cell, unit_key};
use crate::{GameWorld, UnitKind};
use aoe_core::{ChunkCoord, EntityId, SPATIAL_CHUNK_TILES, TileCoord, TileRect, WorldPosition};
use std::collections::BTreeSet;

/// Every square is looked at once in this time.
const VISIT_SECONDS: u64 = 5;
/// Every square's numbers step once in this time.
const STEP_SECONDS: u64 = 60;
/// Alone this long, a range folds its animals back into numbers.
const SLEEP_SECONDS: u64 = 300;
/// Chunks along one side of a square.
const CHUNKS: i32 = RANGE_TILES / SPATIAL_CHUNK_TILES;
const CELLS: i32 = RANGE_TILES / CELL_TILES;

impl GameWorld {
    pub(crate) fn advance_wildlife_ranges(&mut self) {
        let hunted: BTreeSet<EntityId> = self.wildlife.hunts.values().map(|j| j.animal).collect();
        self.visit_ranges(&hunted);
        self.step_ranges(&hunted);
    }

    /// The squares of the map whose turn this tick is, out of `seconds`.
    fn squares_due(&self, seconds: u64) -> Vec<RangeId> {
        let period = seconds * u64::from(self.config.tick_hz);
        let side = |tiles: i32| u64::try_from((tiles + RANGE_TILES - 1) / RANGE_TILES).unwrap_or(0);
        let columns = side(self.config.width_tiles);
        let squares = columns * side(self.config.height_tiles);
        (self.tick.0 % period..squares)
            .step_by(period as usize)
            .map(|n| ((n % columns) as i32, (n / columns) as i32))
            .collect()
    }

    /// Wakes the squares somebody looks into, and folds those long left alone.
    fn visit_ranges(&mut self, hunted: &BTreeSet<EntityId>) {
        let due = self.squares_due(VISIT_SECONDS);
        let regions: Vec<TileRect> = self.watched_regions().collect();
        let prey: BTreeSet<RangeId> = hunted
            .iter()
            .filter_map(|id| self.wildlife.animals.get(id))
            .map(|animal| range_of(animal.home.tile_floor()))
            .collect();
        let land = self.has_wild_land();
        let now = self.tick.0;
        let alone = now.saturating_sub(SLEEP_SECONDS * u64::from(self.config.tick_hz));
        for id in due {
            if (prey.contains(&id) || self.looked_into(id, &regions))
                && self.wildlife.ranges.want(id, now, land)
            {
                self.wake_range(id);
            }
            if self
                .wildlife
                .ranges
                .get(id)
                .is_some_and(|range| range.awake && range.seen < alone)
            {
                self.fold_range(id, hunted);
            }
        }
    }

    /// A person's camera or unit is in or beside the square, or a computer
    /// player's villager without work can see into it.
    fn looked_into(&self, id: RangeId, regions: &[TileRect]) -> bool {
        let min = TileCoord::new((id.0 - 1) * RANGE_TILES, (id.1 - 1) * RANGE_TILES);
        let max = TileCoord::new((id.0 + 2) * RANGE_TILES, (id.1 + 2) * RANGE_TILES);
        if regions
            .iter()
            .any(|r| r.min.x < max.x && r.max.x > min.x && r.min.y < max.y && r.max.y > min.y)
        {
            return true;
        }
        // The players with somebody in the square's chunks and `ring` round them.
        let found = |ring: i32, wanted: &dyn Fn(bool) -> bool| {
            (id.1 * CHUNKS - ring..(id.1 + 1) * CHUNKS + ring).any(|y| {
                (id.0 * CHUNKS - ring..(id.0 + 1) * CHUNKS + ring).any(|x| {
                    self.chunks
                        .presence
                        .players(ChunkCoord { x, y })
                        .any(|p| wanted(self.vision.human_seats.contains(&p)))
                })
            })
        };
        found(CHUNKS, &|person| person) || (found(1, &|person| !person) && self.idle_eyes(id))
    }

    fn idle_eyes(&self, id: RangeId) -> bool {
        let around = |at: i32| at * CELLS - 1..=(at + 1) * CELLS;
        around(id.1).any(|y| {
            around(id.0).any(|x| {
                self.wildlife
                    .unit_cells
                    .get(&unit_key((x, y)))
                    .is_some_and(|bucket| {
                        bucket.units.iter().any(|u| {
                            u.alive
                                && u.kind == UnitKind::Villager
                                && !self.vision.human_seats.contains(&u.player)
                                && !self.economy.gatherers.contains_key(&u.id)
                                && !self.economy.builders.contains_key(&u.id)
                                && !self.wildlife.hunts.contains_key(&u.id)
                        })
                    })
            })
        })
    }

    fn step_ranges(&mut self, hunted: &BTreeSet<EntityId>) {
        let mut due = self.squares_due(STEP_SECONDS);
        due.retain(|&id| self.wildlife.ranges.get(id).is_some());
        if due.is_empty() {
            return;
        }
        let settled = self.note_land_use(&due.iter().copied().collect());
        let changes = self.wildlife.ranges.step_ids(&due);
        if !changes.is_empty() {
            self.wildlife.revision += 1;
        }
        for change in changes {
            self.follow_change(change, hunted);
        }
        self.keep_clear_of(&settled, &due, hunted);
        self.fill_awake_ranges(&due, &settled);
    }

    fn wake_range(&mut self, id: RangeId) {
        let Some(range) = self.wildlife.ranges.get(id) else {
            return;
        };
        if !range.seeded && self.has_wild_land() {
            self.seed_range(id);
        }
        let settled = self.note_land_use(&BTreeSet::from([id]));
        self.spawn_missing(id, &settled, false);
        self.wildlife.ranges.set_awake(id, true);
        self.wildlife.revision += 1;
    }

    /// Folds a range only while all its animals are at rest and unwatched; one
    /// that is not keeps the range awake for another look. Carcasses are not
    /// listed, so their food stays.
    fn fold_range(&mut self, id: RangeId, hunted: &BTreeSet<EntityId>) {
        let members: Vec<_> = self
            .wildlife
            .members
            .get(&id)
            .map(|ids| ids.iter().copied().collect())
            .unwrap_or_default();
        if !members.iter().all(|&a| self.may_vanish(a, hunted)) {
            return;
        }
        for animal in members {
            self.remove_animal(animal);
        }
        self.wildlife.ranges.set_awake(id, false);
        self.wildlife.revision += 1;
    }

    /// Whole, idle, not hunted and seen by no person.
    pub(super) fn may_vanish(&self, id: EntityId, hunted: &BTreeSet<EntityId>) -> bool {
        let Some(a) = self.animal(id) else {
            return true;
        };
        a.hp == a.kind.rules().hp
            && a.task == crate::AnimalTask::Idle
            && !a.moving
            && a.target.is_none()
            && self.unnoticed(a.position)
            && !hunted.contains(&id)
    }

    /// No person's unit near and no person's view on `at`.
    pub(super) fn unnoticed(&self, at: WorldPosition) -> bool {
        let (cx, cy) = cell(at);
        let tile = at.tile_floor();
        let person = (cy - 1..=cy + 1).any(|y| {
            (cx - 1..=cx + 1).any(|x| {
                self.wildlife
                    .unit_cells
                    .get(&unit_key((x, y)))
                    .is_some_and(|bucket| {
                        bucket
                            .units
                            .iter()
                            .any(|u| u.alive && self.vision.human_seats.contains(&u.player))
                    })
            })
        });
        !person && !self.watched_rect(TileRect::new(tile, TileCoord::new(tile.x + 1, tile.y + 1)))
    }
}
