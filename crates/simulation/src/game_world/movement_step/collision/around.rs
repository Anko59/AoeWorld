//! The bodies around a unit that tries many short steps from one place.
//! They are looked up once; each step then only compares distances.
use super::{Neighborhood, SweepPolicy};
use crate::{GameWorld, UnitTask};
use aoe_core::{TileCoord, WorldPosition};
use std::cell::Cell;

/// Bodies a step may run into: where each stands from here, and the square of
/// the distance it keeps.
pub(in crate::game_world) struct Around {
    bodies: Vec<(i64, i64, i64)>,
    /// The body that stopped the last step most often stops the next one too.
    last: Cell<usize>,
}

impl Around {
    /// Whether the step by (`dx`, `dy`) runs into nobody.
    fn clear(&self, dx: i64, dy: i64) -> bool {
        let length = dx * dx + dy * dy;
        let hit = |&(x, y, squared): &(i64, i64, i64)| {
            let dot = x * dx + y * dy;
            if dot <= 0 {
                false
            } else if dot >= length {
                (x - dx) * (x - dx) + (y - dy) * (y - dy) < squared
            } else {
                let cross = x * dy - y * dx;
                cross * cross < squared * length
            }
        };
        if self.bodies.get(self.last.get()).is_some_and(hit) {
            return false;
        }
        match self.bodies.iter().position(hit) {
            Some(body) => {
                self.last.set(body);
                false
            }
            None => true,
        }
    }
}

impl GameWorld {
    /// The bodies that steps of at most `reach` on either axis from where the
    /// unit stands may run into, for a unit that may leave those it already
    /// overlaps. Nothing where a step needs the whole sweep: beside a tile too
    /// full to read, among very large bodies, and for a mover stuck so long
    /// that it may pass through others.
    pub(in crate::game_world) fn bodies_around(
        &self,
        index: usize,
        reach: i32,
        cells: &Neighborhood<'_>,
    ) -> Option<Around> {
        let unit = &self.units[index].state;
        let from = unit.position;
        let at = |n: i32| WorldPosition::new(from.x.saturating_add(n), from.y.saturating_add(n));
        if self.collisions.overfull_near(at(-reach), at(reach)) {
            return None;
        }
        let own = unit.kind.collision_radius();
        let largest = self.collisions.maximum_radii()[usize::from(unit.kind.is_naval())];
        // A sweep looks no further than this from the middle of its step.
        if largest + (reach + 1) / 2 > 768 {
            return None;
        }
        let policy = self.sweep_policy(index, from, unit);
        if policy.blocked >= 16 && unit.task == UnitTask::Moving {
            return None;
        }
        let wide = own + largest;
        let (min, max) = (
            at(-reach - wide).tile_floor(),
            at(reach + wide).tile_floor(),
        );
        let mut bodies = Vec::new();
        for y in min.y..=max.y {
            for x in min.x..=max.x {
                for body in cells.bodies(TileCoord::new(x, y)) {
                    let (x, y) = (
                        i64::from(body.at.x) - i64::from(from.x),
                        i64::from(body.at.y) - i64::from(from.y),
                    );
                    if x.abs().max(y.abs()) > i64::from(reach + wide) || body.id == unit.id {
                        continue;
                    }
                    let Some(r) = self.kept_distance(index, body.id, policy) else {
                        continue;
                    };
                    if r > i64::from(wide) {
                        return None;
                    }
                    // Bodies already overlapped may be left in any direction.
                    if x * x + y * y >= r * r {
                        bodies.push((x, y, r * r));
                    }
                }
            }
        }
        Some(Around {
            bodies,
            last: Cell::new(0),
        })
    }

    /// The distance the unit at `index` keeps from the body `id`; nothing when
    /// it may pass through it.
    pub(in crate::game_world) fn probe_bodies(
        &self,
        index: usize,
        reach: i32,
        salt: u64,
        mut each: impl FnMut(u32, i32, i32, Option<i64>),
    ) -> bool {
        let unit = &self.units[index].state;
        let from = unit.position;
        let cells = self.collisions.neighborhood(from, unit.kind.is_naval(), salt);
        let wide = unit.kind.collision_radius()
            + self.collisions.maximum_radii()[usize::from(unit.kind.is_naval())];
        let at = |n: i32| WorldPosition::new(from.x.saturating_add(n), from.y.saturating_add(n));
        let policy = self.sweep_policy(index, from, unit);
        let (min, max) = (at(-reach - wide).tile_floor(), at(reach + wide).tile_floor());
        for y in min.y..=max.y {
            for x in min.x..=max.x {
                for body in cells.bodies(TileCoord::new(x, y)) {
                    if body.id != unit.id {
                        each(body.id.0, body.at.x, body.at.y, self.kept_distance(index, body.id, policy));
                    }
                }
            }
        }
        self.collisions.overfull_near(at(-reach), at(reach))
    }

    fn kept_distance(
        &self,
        index: usize,
        id: aoe_core::EntityId,
        policy: SweepPolicy,
    ) -> Option<i64> {
        let unit = &self.units[index].state;
        let record = &self.units[self.collisions.unit_index(id)];
        let other = &record.state;
        let file = policy.file && other.player == unit.player;
        let together = other.moving
            && record.formation.is_some()
            && record.formation == self.units[index].formation;
        if other.hp == 0 || file || together {
            return None;
        }
        Some(
            if policy.stalled_work && other.player == unit.player && !other.moving {
                crate::game_world::movement_step::contact::stalled_work_distance(
                    unit,
                    other,
                    policy.blocked,
                )
            } else {
                self.movement_contact_distance(
                    unit,
                    other,
                    policy.soft,
                    policy.narrow_water,
                    policy.work_squeeze,
                )
            },
        )
    }

    /// Whether the unit may step to `to`, as `collision_sweep_neighborhood`
    /// answers for a unit that repairs an overlap.
    pub(in crate::game_world) fn step_around_clear(
        &self,
        index: usize,
        to: WorldPosition,
        around: &Around,
    ) -> bool {
        let from = self.units[index].state.position;
        let clear = around.clear(
            i64::from(to.x) - i64::from(from.x),
            i64::from(to.y) - i64::from(from.y),
        );
        #[cfg(test)]
        crate::game_world::route_scheduler::GroupWork::unmeasured(|| {
            assert_eq!(
                clear,
                self.collision_sweep_full(index, from, to, false, true, None),
                "a step looked up once differs from its sweep"
            );
        });
        clear
    }
}
