//! Movement speed of a formation along the road.
use super::*;

impl GameWorld {
    /// Members of the same kind and player share their physical cap for
    /// this scan. Keep the road bonus and the formation limit per body.
    pub(in super::super) fn member_speeds(
        &self,
    ) -> impl FnMut(UnitKind, PlayerId) -> (u64, u64) + '_ {
        let mut last = None;
        move |kind, player| {
            if let Some((key, speed)) = last
                && key == (kind, player)
            {
                return speed;
            }
            let speed = self.movement_speed(kind, player);
            last = Some(((kind, player), speed));
            speed
        }
    }

    pub(in super::super) fn group_speed(&self, group: &Group) -> ((u64, u64), bool) {
        let end = group.path.points.last().copied().unwrap_or(group.anchor);
        let mut front_near_end = path::squared(group.anchor, end) <= (4 * 1024_i64).pow(2);
        let mut speeds = self.member_speeds();
        let mut slowest: Option<(u64, u64)> = None;
        let slower = |a: (u64, u64), b: (u64, u64)| {
            u128::from(a.0) * u128::from(b.1) < u128::from(b.0) * u128::from(a.1)
        };
        for member in &group.members {
            self.group_work.members(1);
            let Some(&i) = self.lookup.get(&member.id) else {
                continue;
            };
            let u = &self.units[i].state;
            if !front_near_end && member.following_corridor {
                front_near_end = path::squared(u.position, end) <= (4 * 1024_i64).pow(2);
            }
            let pace = group.limited_speed(speeds(u.kind, u.player));
            // A road can only raise a member's speed. Once a slower or
            // equal member sets the pace this tile cannot affect it.
            if slowest.is_some_and(|best| !slower(pace, best)) {
                continue;
            }
            let actual = self.road_speed(u.kind, u.position, pace);
            if slowest.is_none_or(|best| slower(actual, best)) {
                slowest = Some(actual);
            }
        }
        let speed = slowest.unwrap_or((0, 1));
        (speed, front_near_end)
    }
}
