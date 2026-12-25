//! Movement speed of a formation along the road.
use super::*;
use crate::game_world::economy::road_pace;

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

    /// The pace of the slowest member, off the road.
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
            if slowest.is_none_or(|best| slower(pace, best)) {
                slowest = Some(pace);
            }
        }
        let speed = slowest.unwrap_or((0, 1));
        (speed, front_near_end)
    }

    /// A group goes at the pace of the ground under its anchor: a company
    /// is broader than a road, and on a road all of it keeps the road's pace.
    pub(in super::super) fn member_pace(
        &self,
        group: &Group,
        unit: &crate::GameUnit,
        speed: (u64, u64),
    ) -> (u64, u64) {
        let on = self.on_road(unit.kind, group.anchor) || self.on_road(unit.kind, unit.position);
        road_pace(speed, on)
    }
}
