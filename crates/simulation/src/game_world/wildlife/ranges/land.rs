//! Settled land: it carries fewer animals, and they stay away from buildings.
use super::{RANGE_TILES, RangeId, range_of};
use crate::GameWorld;
use crate::game_world::wildlife::{CELL_TILES, cell, cell_of, distance};
use aoe_core::{EntityId, TileCoord, TileRect, WorldPosition};
use std::collections::{BTreeMap, BTreeSet};

/// How close to a building an animal will not live.
const SHY_TILES: i32 = 4;
const CELLS: i32 = RANGE_TILES / CELL_TILES;
/// Where animals can stand apart within one free cell.
const SPOTS: [(i32, i32); 9] = [
    (0, 0),
    (2, 0),
    (0, 2),
    (-2, 0),
    (0, -2),
    (2, 2),
    (-2, 2),
    (2, -2),
    (-2, -2),
];

/// By cell, the ground near a building.
pub(super) type Settled = BTreeMap<(i32, i32), Vec<TileRect>>;

fn near_building(settled: &Settled, tile: TileCoord) -> bool {
    settled.get(&cell_of(tile)).is_some_and(|around| {
        around
            .iter()
            .any(|r| (r.min.x..r.max.x).contains(&tile.x) && (r.min.y..r.max.y).contains(&tile.y))
    })
}

impl GameWorld {
    /// The share of each range that no building has taken, by cells.
    pub(super) fn note_land_use(&mut self) -> Settled {
        let mut settled = Settled::new();
        if self.wildlife.ranges.is_empty() {
            return settled;
        }
        for building in self.buildings() {
            let (min, max) = (building.footprint.min, building.footprint.max);
            let around = TileRect::new(
                TileCoord::new(min.x - SHY_TILES, min.y - SHY_TILES),
                TileCoord::new(max.x + SHY_TILES, max.y + SHY_TILES),
            );
            let from = cell_of(around.min);
            let to = cell_of(TileCoord::new(around.max.x - 1, around.max.y - 1));
            for y in from.1..=to.1 {
                for x in from.0..=to.0 {
                    settled.entry((x, y)).or_default().push(around);
                }
            }
        }
        let mut taken: BTreeMap<RangeId, u32> = BTreeMap::new();
        for &(x, y) in settled.keys() {
            *taken
                .entry((x.div_euclid(CELLS), y.div_euclid(CELLS)))
                .or_default() += 1;
        }
        let ids: Vec<_> = self.wildlife.ranges.ids().collect();
        for id in ids {
            let used = taken.get(&id).copied().unwrap_or(0);
            let free = 1000 - used * 1000 / (CELLS * CELLS) as u32;
            self.wildlife.ranges.set_land(id, free as u16);
        }
        settled
    }

    /// The nearest open ground of the range that no building is near and no
    /// other animal of it has made its home.
    fn vacant_ground(
        &self,
        id: RangeId,
        settled: &Settled,
        from: WorldPosition,
        taken: &BTreeSet<(i32, i32)>,
    ) -> Option<TileCoord> {
        let mut free: Vec<_> = (0..CELLS * CELLS)
            .map(|n| (id.0 * CELLS + n % CELLS, id.1 * CELLS + n / CELLS))
            .filter(|at| !settled.contains_key(at))
            .filter_map(|(x, y)| {
                let tile = TileCoord::new(
                    x * CELL_TILES + CELL_TILES / 2,
                    y * CELL_TILES + CELL_TILES / 2,
                );
                let at = WorldPosition::from_tile_center(tile).ok()?;
                Some((distance(at, from), tile))
            })
            .collect();
        free.sort_unstable_by_key(|&(gap, tile)| (gap, tile.y, tile.x));
        free.into_iter()
            .flat_map(|(_, centre)| {
                SPOTS.map(|(dx, dy)| TileCoord::new(centre.x + dx, centre.y + dy))
            })
            .find(|&tile| {
                !taken.contains(&(tile.x, tile.y))
                    && self.tile_free(tile)
                    && self.animal_spawn_open(tile)
            })
    }

    /// Wild animals near a building make their home elsewhere in their range.
    /// One that is walled in, or unwatched, is moved there at once.
    pub(super) fn keep_clear_of(&mut self, settled: &Settled) {
        if settled.is_empty() {
            return;
        }
        let hunted: BTreeSet<EntityId> = self.wildlife.hunts.values().map(|j| j.animal).collect();
        let close: Vec<EntityId> = self
            .wildlife
            .members
            .values()
            .flat_map(|ids| ids.iter().copied())
            .filter(|id| {
                !hunted.contains(id)
                    && self
                        .animal(*id)
                        .is_some_and(|a| near_building(settled, a.position.tile_floor()))
            })
            .collect();
        // Every home a wild animal has, so no two get the same one.
        let mut taken: BTreeSet<(i32, i32)> = self
            .wildlife
            .members
            .values()
            .flat_map(|ids| ids.iter())
            .filter_map(|id| self.wildlife.animals.get(id))
            .map(|animal| {
                let home = animal.home.tile_floor();
                (home.x, home.y)
            })
            .collect();
        for id in close {
            let Some(animal) = self.wildlife.animals.get(&id).copied() else {
                continue;
            };
            let at = animal.state.position;
            let range = range_of(animal.home.tile_floor());
            let Some(spot) = self
                .vacant_ground(range, settled, at, &taken)
                .and_then(|tile| self.herd_place(tile))
            else {
                continue;
            };
            let tile = at.tile_floor();
            let jump = !self.tile_passable(tile)
                || !self.animal_spawn_open(tile)
                || (self.unnoticed(at) && self.unnoticed(spot));
            // A boar has no walk of its own: it waits until nobody looks.
            if !jump && animal.state.kind.is_quarry() {
                continue;
            }
            self.wildlife
                .ranges
                .set_anchor(range, animal.state.kind, spot.tile_floor());
            taken.insert((spot.tile_floor().x, spot.tile_floor().y));
            let Some(a) = self.wildlife.animals.get_mut(&id) else {
                continue;
            };
            a.home = spot;
            a.herd = None;
            if jump {
                a.graze = None;
                a.state.position = spot;
                self.unindex_animal(id, cell(at));
                self.wildlife
                    .cells
                    .entry(cell(spot))
                    .or_default()
                    .insert(id);
                self.wildlife.wake_animal(id);
            } else {
                a.graze = Some(spot);
                self.wildlife.engaged.insert(id);
            }
        }
    }
}
