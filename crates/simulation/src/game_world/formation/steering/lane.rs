//! Where across the route a soldier walks whom the ground took out of his rank.
use super::*;

/// `target` without what lies ahead of `from` along the road.
fn beside(target: WorldPosition, from: WorldPosition, along: WorldPosition) -> WorldPosition {
    let (x, y) = (i64::from(along.x), i64::from(along.y));
    let ahead = i64::from(target.x - from.x) * x + i64::from(target.y - from.y) * y;
    let length = x * x + y * y;
    if ahead <= 0 || length == 0 {
        return target;
    }
    WorldPosition::new(
        target.x - (x * ahead / length) as i32,
        target.y - (y * ahead / length) as i32,
    )
}

impl Member {
    /// A lane beside a bending road leans forward: a man ahead of his row then
    /// has a target before him at every step, walks at full pace and never
    /// falls back into the column. He only steps sideways instead.
    pub(super) fn fall_back(&mut self, path: &path::Path, from: WorldPosition) {
        let (_, along) = path.point(self.progress, &mut { self.cursor });
        self.target = beside(self.target, from, along);
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_beside_the_road_keeps_its_side_and_loses_its_lead() {
        let at = |x, y| WorldPosition::new(x, y);
        assert_eq!(beside(at(100, -40), at(0, 0), at(2048, 0)), at(0, -40));
        assert_eq!(beside(at(-30, -40), at(0, 0), at(2048, 0)), at(-30, -40));
        assert_eq!(beside(at(10, 10), at(0, 0), at(512, 512)), at(0, 0));
    }
}
