//! A local detour starts at the exact position and can enter nine lattice
//! points. Look for an occupant of every point in one visit to the cells.
//! More arrivals cannot open an exit. Only the bodies used in the proof
//! need checking when the unit's turn comes.
use super::super::refinement::{RADIUS, STEP};
use crate::GameWorld;
use aoe_core::{EntityId, TileCoord, WorldPosition};

#[derive(Debug)]
pub(in crate::game_world::movement_step) struct Boxed {
    from: WorldPosition,
    own: i32,
    bodies: Vec<(EntityId, WorldPosition, i32)>,
}

impl GameWorld {
    /// All land circles that a fixed-goal search can read. The exact goal
    /// can be anywhere in its lattice square. A swept segment between two
    /// points of the window stays inside it. Avoid a speculative search
    /// among movers or where a rotating overflow sample could change.
    pub(in crate::game_world::movement_step) fn detour_circles(
        &self,
        index: usize,
        mut accept: impl FnMut((WorldPosition, i32)) -> bool,
    ) -> bool {
        let unit = &self.units[index].state;
        let from = unit.position;
        let reach = unit.kind.collision_radius() + self.collisions.maximum_radii()[0];
        let edge = |p: i32, offset: i32| (p.div_euclid(STEP) + offset) * STEP;
        let min = WorldPosition::new(edge(from.x, -RADIUS) - reach, edge(from.y, -RADIUS) - reach);
        let max = WorldPosition::new(
            edge(from.x, RADIUS + 1) + reach,
            edge(from.y, RADIUS + 1) + reach,
        );
        if !self.collisions.proposals_stand(min, max) {
            return false;
        }
        let cells = self.collisions.neighborhood(from, false, 0);
        for y in min.tile_floor().y..=max.tile_floor().y {
            for x in min.tile_floor().x..=max.tile_floor().x {
                for body in cells.bodies(TileCoord::new(x, y)) {
                    if body.id == unit.id {
                        continue;
                    }
                    let other = &self.units[self.collisions.unit_index(body.id)].state;
                    if other.hp > 0
                        && (other.moving || !accept((body.at, other.kind.collision_radius())))
                    {
                        return false;
                    }
                }
            }
        }
        true
    }

    pub(in crate::game_world::movement_step) fn try_boxed(
        &self,
        index: usize,
    ) -> Option<Box<Boxed>> {
        let unit = &self.units[index].state;
        if unit.kind.is_naval() || self.has_work_task(unit.id) {
            return None;
        }
        let from = unit.position;
        let own = unit.kind.collision_radius();
        let base = WorldPosition::new(
            from.x.div_euclid(STEP) * STEP,
            from.y.div_euclid(STEP) * STEP,
        );
        let reach = own + self.collisions.maximum_radii()[0] + STEP;
        let min = WorldPosition::new(base.x - reach, base.y - reach).tile_floor();
        let max = WorldPosition::new(base.x + reach, base.y + reach).tile_floor();
        let cells = self.collisions.neighborhood(
            from,
            false,
            self.tick.0.wrapping_add(u64::from(unit.id.0)),
        );
        let mut open = 0x1ff_u16;
        let mut bodies = Vec::new();
        for y in min.y..=max.y {
            for x in min.x..=max.x {
                for body in cells.bodies(TileCoord::new(x, y)) {
                    if body.id == unit.id {
                        continue;
                    }
                    let (dx, dy) = (base.x - body.at.x, base.y - body.at.y);
                    if dx.abs().max(dy.abs()) >= reach {
                        continue;
                    }
                    let other = &self.units[self.collisions.unit_index(body.id)].state;
                    let radius = other.kind.collision_radius();
                    let distance = own + radius;
                    if other.hp == 0 || dx.abs().max(dy.abs()) >= distance + STEP {
                        continue;
                    }
                    let before = open;
                    let mut points = open;
                    while points != 0 {
                        let n = points.trailing_zeros() as i32;
                        points &= points - 1;
                        let px = dx + (n % 3 - 1) * STEP;
                        let py = dy + (n / 3 - 1) * STEP;
                        if px * px + py * py < distance * distance {
                            open &= !(1 << n);
                        }
                    }
                    if open != before {
                        bodies.push((body.id, body.at, radius));
                        if open == 0 {
                            return Some(Box::new(Boxed { from, own, bodies }));
                        }
                    }
                }
            }
        }
        None
    }

    pub(in crate::game_world::movement_step) fn still_boxed(
        &self,
        index: usize,
        proof: &Boxed,
    ) -> bool {
        let unit = &self.units[index].state;
        unit.position == proof.from
            && !unit.kind.is_naval()
            && unit.kind.collision_radius() == proof.own
            && proof.bodies.iter().all(|&(id, position, radius)| {
                if self.collisions.sampling_slot(id) == u64::MAX {
                    return false;
                }
                let other = &self.units[self.collisions.unit_index(id)].state;
                id != unit.id
                    && other.hp > 0
                    && !other.kind.is_naval()
                    && position == other.position
                    && radius == other.kind.collision_radius()
            })
    }
}
