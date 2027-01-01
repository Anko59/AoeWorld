//! Settled land: it carries fewer animals, and they stay away from buildings.
use super::{RANGE_TILES, RangeId};
use crate::GameWorld;
use crate::game_world::wildlife::{CELL_TILES, cell_of, distance};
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

pub(super) fn near_building(settled: &Settled, tile: TileCoord) -> bool {
    settled.get(&cell_of(tile)).is_some_and(|around| {
        around
            .iter()
            .any(|r| (r.min.x..r.max.x).contains(&tile.x) && (r.min.y..r.max.y).contains(&tile.y))
    })
}

impl GameWorld {
    /// Only actual structures displace animals. A private plan in the fog
    /// must not give itself away by moving a herd. Skip empty cells, even
    /// when a town elsewhere on the map has thousands of buildings.
    pub(super) fn wildlife_buildings(&self, bounds: TileRect) -> BTreeSet<EntityId> {
        use crate::game_world::unit_index::presence::PRESENCE_CELL_TILES as SIDE;
        let mut buildings = BTreeSet::new();
        let cells = |a: i32, b: i32| a.div_euclid(SIDE)..=(b - 1).div_euclid(SIDE);
        for row in cells(bounds.min.y, bounds.max.y) {
            for col in cells(bounds.min.x, bounds.max.x) {
                let at = TileCoord::new(col * SIDE, row * SIDE);
                if self
                    .vision
                    .building_cells
                    .players_at_cell(at)
                    .next()
                    .is_none()
                {
                    continue;
                }
                for y in at.y.max(bounds.min.y)..(at.y + SIDE).min(bounds.max.y) {
                    for x in at.x.max(bounds.min.x)..(at.x + SIDE).min(bounds.max.x) {
                        if let Some(id) = self.building_at_tile(TileCoord::new(x, y)) {
                            buildings.insert(id);
                        }
                    }
                }
            }
        }
        buildings
    }

    /// The share of each of `ids` that no building has taken, by cells, and
    /// the ground there that animals keep off.
    pub(super) fn note_land_use(&mut self, ids: &BTreeSet<RangeId>) -> Settled {
        let mut settled = Settled::new();
        let mut nearby = BTreeSet::new();
        for &(x, y) in ids {
            let left = x * RANGE_TILES;
            let top = y * RANGE_TILES;
            nearby.extend(self.wildlife_buildings(TileRect::new(
                TileCoord::new(left - SHY_TILES, top - SHY_TILES),
                TileCoord::new(
                    left + RANGE_TILES + SHY_TILES,
                    top + RANGE_TILES + SHY_TILES,
                ),
            )));
        }
        for id in nearby {
            let Some(building) = self.economy.buildings.get(&id) else {
                continue;
            };
            let (min, max) = (building.footprint.min, building.footprint.max);
            let around = TileRect::new(
                TileCoord::new(min.x - SHY_TILES, min.y - SHY_TILES),
                TileCoord::new(max.x + SHY_TILES, max.y + SHY_TILES),
            );
            let from = cell_of(around.min);
            let to = cell_of(TileCoord::new(around.max.x - 1, around.max.y - 1));
            for y in from.1..=to.1 {
                for x in from.0..=to.0 {
                    if ids.contains(&(x.div_euclid(CELLS), y.div_euclid(CELLS))) {
                        settled.entry((x, y)).or_default().push(around);
                    }
                }
            }
        }
        let mut taken: BTreeMap<RangeId, u32> = BTreeMap::new();
        for &(x, y) in settled.keys() {
            *taken
                .entry((x.div_euclid(CELLS), y.div_euclid(CELLS)))
                .or_default() += 1;
        }
        for &id in ids {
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
    /// Those nobody watches leave the map at once, walled in or not, and come
    /// back on open ground; the others walk.
    pub(super) fn keep_clear_of(
        &mut self,
        settled: &Settled,
        due: &[RangeId],
        hunted: &BTreeSet<EntityId>,
    ) {
        if settled.is_empty() {
            return;
        }
        for &range in due {
            let members: Vec<EntityId> = self
                .wildlife
                .members
                .get(&range)
                .map(|ids| ids.iter().copied().collect())
                .unwrap_or_default();
            // Every home here, so no two get the same one.
            let mut taken: BTreeSet<(i32, i32)> = members
                .iter()
                .filter_map(|id| self.wildlife.animals.get(id))
                .map(|animal| {
                    let home = animal.home.tile_floor();
                    (home.x, home.y)
                })
                .collect();
            for id in members {
                let Some(animal) = self.wildlife.animals.get(&id).copied() else {
                    continue;
                };
                let at = animal.state.position;
                if hunted.contains(&id) || !near_building(settled, at.tile_floor()) {
                    continue;
                }
                let gone = self.may_vanish(id, hunted);
                // A boar has no walk of its own: it waits until nobody looks.
                if !gone && animal.state.kind.is_quarry() {
                    continue;
                }
                let Some(spot) = self
                    .vacant_ground(range, settled, at, &taken)
                    .and_then(|tile| self.herd_place(tile))
                else {
                    continue;
                };
                self.wildlife
                    .ranges
                    .set_anchor(range, animal.state.kind, spot.tile_floor());
                taken.insert((spot.tile_floor().x, spot.tile_floor().y));
                if gone {
                    self.remove_animal(id);
                } else if let Some(a) = self.wildlife.animals.get_mut(&id) {
                    a.home = spot;
                    a.herd = None;
                    a.graze = Some(spot);
                    self.wildlife.engaged.insert(id);
                }
            }
        }
    }
}
