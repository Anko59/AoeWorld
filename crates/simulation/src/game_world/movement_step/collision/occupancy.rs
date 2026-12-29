//! Occupancy checks for movement and shared gathering positions.
use super::{GameWorld, WorldPosition, window};
use aoe_core::EntityId;

impl GameWorld {
    pub(in crate::game_world::movement_step) fn collision_occupied(
        &self,
        index: usize,
        at: WorldPosition,
        stationary: bool,
    ) -> bool {
        self.occupied_by(index, at, stationary, |_| true)
    }

    /// `position_occupied`, by the units `counts` accepts.
    pub(in crate::game_world) fn occupied_by(
        &self,
        index: usize,
        at: WorldPosition,
        stationary: bool,
        counts: impl Fn(EntityId) -> bool,
    ) -> bool {
        let unit = &self.units[index].state;
        let largest = self.collisions.maximum_radii()[usize::from(unit.kind.is_naval())];
        self.collisions.blocked_in(
            (at, unit.kind.collision_radius() + 512),
            window(at, unit.kind.collision_radius() + largest),
            unit.kind.is_naval(),
            self.tick.0.wrapping_add(u64::from(unit.id.0)),
            &self.group_work,
            |id| {
                if id == unit.id {
                    return false;
                }
                let other = &self.units[self.collisions.unit_index(id)].state;
                let r = self.naval_worker_distance(unit, other).unwrap_or_else(|| {
                    i64::from(unit.kind.collision_radius() + other.kind.collision_radius())
                });
                let x = i64::from(at.x) - i64::from(other.position.x);
                let y = i64::from(at.y) - i64::from(other.position.y);
                other.hp > 0
                    && (!stationary || !other.moving)
                    && x * x + y * y < r * r
                    && counts(id)
            },
            |_| true,
        )
    }
}
