//! The places of one detour search that bodies already cover.
//! A search asks about many points of one small lattice. Each map cell is read
//! once, when a point first comes near it, and marks every point its bodies
//! cover; a question about a point is then one bit.
use super::{CELLS, RADIUS, SIDE, STEP};
use crate::GameWorld;
use aoe_core::{TileCoord, WorldPosition};

/// Cells the widest lattice (half-tile steps) and the widest reach around it
/// can touch, on each axis.
const TILES: i32 = ((SIDE as i32 - 1) * 2 * STEP + 2 * 1024) / 1024 + 1;
const _: () = assert!(TILES * TILES <= 128);

pub(super) struct Places<'a> {
    world: &'a GameWorld,
    index: usize,
    stationary: bool,
    step: i32,
    /// The lattice point of slot 0.
    first: TileCoord,
    /// The map cell of bit 0 of `read`.
    corner: TileCoord,
    reach: i32,
    read: u128,
    covered: [u64; CELLS.div_ceil(64)],
}

impl<'a> Places<'a> {
    pub(super) fn new(
        world: &'a GameWorld,
        index: usize,
        start: TileCoord,
        step: i32,
        stationary: bool,
    ) -> Self {
        debug_assert!(step <= 2 * STEP);
        let first = TileCoord::new(start.x - RADIUS, start.y - RADIUS);
        // No hull is wider than 512, so no body beyond this touches a point.
        let reach = world.units[index].state.kind.collision_radius() + 512;
        Self {
            world,
            index,
            stationary,
            step,
            first,
            corner: WorldPosition::new(first.x * step - reach, first.y * step - reach).tile_floor(),
            reach,
            read: 0,
            covered: [0; CELLS.div_ceil(64)],
        }
    }

    /// Whether a body covers the lattice point in `slot`, as
    /// `position_occupied` answers for its place.
    pub(super) fn taken(&mut self, slot: usize) -> bool {
        let at = WorldPosition::new(
            (self.first.x + (slot % SIDE) as i32) * self.step,
            (self.first.y + (slot / SIDE) as i32) * self.step,
        );
        let min = WorldPosition::new(at.x - self.reach, at.y - self.reach).tile_floor();
        let max = WorldPosition::new(at.x + self.reach, at.y + self.reach).tile_floor();
        for y in min.y..=max.y {
            for x in min.x..=max.x {
                let bit = 1 << ((y - self.corner.y) * TILES + x - self.corner.x);
                if self.read & bit == 0 {
                    self.read |= bit;
                    self.read_cell(TileCoord::new(x, y));
                }
            }
        }
        let taken = self.covered[slot / 64] & (1 << (slot % 64)) != 0;
        #[cfg(test)]
        crate::game_world::route_scheduler::GroupWork::unmeasured(|| {
            assert_eq!(
                taken,
                self.world.position_occupied(self.index, at, self.stationary),
                "a marked place differs from its own question"
            );
        });
        taken
    }

    fn read_cell(&mut self, tile: TileCoord) {
        let world = self.world;
        let unit = &world.units[self.index].state;
        let Some((bodies, overfull)) = world.collisions.cell(tile, unit.kind.is_naval()) else {
            return;
        };
        world.group_work.collision(1 + bodies.len() as u64);
        if overfull {
            // Every point whose surroundings include this cell is refused.
            let low = (tile.x * 1024 - self.reach, tile.y * 1024 - self.reach);
            let high = (
                tile.x * 1024 + 1023 + self.reach,
                tile.y * 1024 + 1023 + self.reach,
            );
            self.cover(low, high, |_, _| true);
            return;
        }
        for body in bodies {
            if body.id == unit.id {
                continue;
            }
            let other = &world.units[world.collisions.unit_index(body.id)].state;
            if other.hp == 0 || (self.stationary && other.moving) {
                continue;
            }
            let r = world.naval_worker_distance(unit, other).unwrap_or_else(|| {
                i64::from(unit.kind.collision_radius() + other.kind.collision_radius())
            });
            let at = other.position;
            let near = r as i32;
            self.cover(
                (at.x - near, at.y - near),
                (at.x + near, at.y + near),
                |x, y| {
                    let (x, y) = (i64::from(x - at.x), i64::from(y - at.y));
                    x * x + y * y < r * r
                },
            );
        }
    }

    /// Marks the lattice points from `low` to `high` that pass `test`.
    fn cover(&mut self, low: (i32, i32), high: (i32, i32), test: impl Fn(i32, i32) -> bool) {
        let step = self.step;
        let last = SIDE as i32 - 1;
        let from = |low: i32, first: i32| (-(-low).div_euclid(step) - first).max(0);
        let to = |high: i32, first: i32| (high.div_euclid(step) - first).min(last);
        for y in from(low.1, self.first.y)..=to(high.1, self.first.y) {
            for x in from(low.0, self.first.x)..=to(high.0, self.first.x) {
                if test((self.first.x + x) * step, (self.first.y + y) * step) {
                    let slot = y as usize * SIDE + x as usize;
                    self.covered[slot / 64] |= 1 << (slot % 64);
                }
            }
        }
    }
}
