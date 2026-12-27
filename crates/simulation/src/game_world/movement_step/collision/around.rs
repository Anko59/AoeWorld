//! The bodies around a unit that tries many short steps from one place.
//! They are looked up once; each step then only compares distances.
use super::{Neighborhood, SweepPolicy};
use crate::{GameWorld, UnitTask};
use aoe_core::{TileCoord, WorldPosition};
use std::cell::Cell;

/// A short sweep only sees bodies within two tiles. A rejected heading
/// stays rejected while this particular contact stays the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::game_world::movement_step) struct Contact {
    id: aoe_core::EntityId,
    x: i32,
    y: i32,
    squared: i32,
}

pub(in crate::game_world) struct Around {
    bodies: Vec<Contact>,
    /// An ordinary sidestep must not deepen an existing overlap. The spawn
    /// repair is allowed to leave one in any direction.
    overlaps: Vec<Contact>,
    /// The body that stopped the last step most often stops the next one too.
    last: Cell<usize>,
}

impl Around {
    pub(in crate::game_world::movement_step) fn blocker(
        &self,
        dx: i64,
        dy: i64,
        repairing: bool,
    ) -> Option<Contact> {
        let length = dx * dx + dy * dy;
        // |other - step|² < |other|² iff twice their dot exceeds |step|².
        if !repairing
            && let Some(&body) = self
                .overlaps
                .iter()
                .find(|c| 2 * (i64::from(c.x) * dx + i64::from(c.y) * dy) > length)
        {
            return Some(body);
        }
        let hit = |c: &Contact| {
            let (x, y, squared) = (i64::from(c.x), i64::from(c.y), i64::from(c.squared));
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
        if let Some(&body) = self.bodies.get(self.last.get()).filter(|c| hit(c)) {
            return Some(body);
        }
        let at = self.bodies.iter().position(hit)?;
        self.last.set(at);
        Some(self.bodies[at])
    }
}

impl GameWorld {
    /// One policy covers all headings unless a tile is sampled, the sweep
    /// clips a large hull, or oncoming traffic can pass in a narrow lane.
    fn fan_radius(&self, index: usize, reach: i32) -> Option<i32> {
        let unit = &self.units[index].state;
        let from = unit.position;
        let at = |n: i32| WorldPosition::new(from.x.saturating_add(n), from.y.saturating_add(n));
        let largest = self.collisions.maximum_radii()[usize::from(unit.kind.is_naval())];
        if largest + (reach + 1) / 2 > 768
            || self.collisions.overfull_near(at(-reach), at(reach))
            || unit.task == UnitTask::Moving
                && self.units[index]
                    .obstruction
                    .is_some_and(|o| o.blocked >= 16 && self.passing_lane(index, from, o.blocked))
        {
            return None;
        }
        Some(unit.kind.collision_radius() + largest)
    }

    /// Check only the contacts that ruled out earlier choices. A friend
    /// that stops, starts work or can now pass may keep a different distance.
    pub(in crate::game_world::movement_step) fn contacts_hold(
        &self,
        index: usize,
        reach: i32,
        contacts: &[Contact],
    ) -> bool {
        if contacts.is_empty() {
            return true;
        }
        let Some(wide) = self.fan_radius(index, reach) else {
            return false;
        };
        let unit = &self.units[index].state;
        let from = unit.position;
        let policy = self.sweep_policy(index, from, unit);
        contacts.iter().all(|c| {
            if self.collisions.sampling_slot(c.id) == u64::MAX {
                return false;
            }
            let other = &self.units[self.collisions.unit_index(c.id)].state;
            other.position.x == from.x + c.x
                && other.position.y == from.y + c.y
                && unit.kind.is_naval() == other.kind.is_naval()
                && self
                    .kept_distance(index, c.id, policy)
                    .is_some_and(|r| r <= i64::from(wide) && r * r == i64::from(c.squared))
        })
    }

    pub(in crate::game_world) fn bodies_around(
        &self,
        index: usize,
        reach: i32,
        cells: &Neighborhood<'_>,
    ) -> Option<Around> {
        let wide = self.fan_radius(index, reach)?;
        let unit = &self.units[index].state;
        let from = unit.position;
        let at = |n: i32| WorldPosition::new(from.x.saturating_add(n), from.y.saturating_add(n));
        let policy = cells.policy(index, from, || self.sweep_policy(index, from, unit));
        let (min, max) = (
            at(-reach - wide).tile_floor(),
            at(reach + wide).tile_floor(),
        );
        let mut bodies = Vec::new();
        let mut overlaps = Vec::new();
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
                    let contact = Contact {
                        id: body.id,
                        x: x as i32,
                        y: y as i32,
                        squared: (r * r) as i32,
                    };
                    if x * x + y * y < r * r {
                        overlaps.push(contact);
                    } else {
                        bodies.push(contact);
                    }
                }
            }
        }
        Some(Around {
            bodies,
            overlaps,
            last: Cell::new(0),
        })
    }

    /// The distance the unit at `index` keeps from the body `id`; nothing when
    /// it may pass through it.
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
        if other.hp == 0 || file || together || (policy.held_up && self.leaves_friend(index, other))
        {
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
        self.around_sweep(index, to, around, true)
    }

    pub(in crate::game_world::movement_step) fn around_sweep(
        &self,
        index: usize,
        to: WorldPosition,
        around: &Around,
        repairing: bool,
    ) -> bool {
        let from = self.units[index].state.position;
        let clear = around
            .blocker(
                i64::from(to.x) - i64::from(from.x),
                i64::from(to.y) - i64::from(from.y),
                repairing,
            )
            .is_none();
        #[cfg(test)]
        crate::game_world::route_scheduler::GroupWork::unmeasured(|| {
            assert_eq!(
                clear,
                self.collision_sweep_full(index, from, to, false, repairing, None),
                "a step looked up once differs from its sweep"
            );
        });
        clear
    }
}
