//! Where across the route a soldier walks whom the ground took out of his rank.
use super::*;

impl GameWorld {
    /// His own lane beside `point` of the route, or as far towards it as open
    /// ground goes: men who walk round a tree keep their width instead of all
    /// falling into one file on the middle of the route.
    pub(super) fn free_lane(
        &self,
        kind: UnitKind,
        point: WorldPosition,
        heading: layout::Rotation,
        across: i32,
    ) -> i32 {
        let side = across.signum();
        let own = across.abs();
        let (mut open, mut next) = (0, own.min(512));
        while next > open {
            let at = heading.oriented(point, WorldPosition::new(side * next, 0));
            self.group_work.collision(1);
            // Half tiles from the middle of this tile to the nearest obstacle.
            let clearance = self.static_clearance(kind, at.tile_floor());
            if clearance == 0 || !self.body_position_clear(kind, at) {
                break;
            }
            open = next;
            next = (next + (i32::from(clearance) * 512 - 1024).max(512)).min(own);
        }
        side * open
    }

    /// The first half tile of a straight step from `from` towards `to`.
    pub(super) fn half_step_clear(
        &self,
        kind: UnitKind,
        from: WorldPosition,
        to: WorldPosition,
    ) -> bool {
        let length = path::distance(from, to).max(1);
        let step = length.min(512);
        let next = WorldPosition::new(
            from.x + (i64::from(to.x - from.x) * step / length) as i32,
            from.y + (i64::from(to.y - from.y) * step / length) as i32,
        );
        self.unit_position_step_clear(kind, from, next)
            .unwrap_or(false)
    }
}
