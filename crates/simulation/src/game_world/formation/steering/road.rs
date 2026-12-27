//! Every man's place lies along the road of his army, not on a stiff block
//! that turns about its middle. When the road bends round a house, a man ahead
//! of the bend stays ahead; the turning block swung him aside or back.
//! Unwatched armies ride by the same rule (`group_ride`).
use super::*;

/// The army's ranks at this moment.
#[derive(Clone, Copy)]
pub(in super::super) struct Frame {
    anchor: WorldPosition,
    progress: i64,
    /// The block about its middle, used without a road and at the goal.
    block: layout::Rotation,
    /// How much of the last block length before the goal is left, and that
    /// length: there the ranks turn to face as ordered.
    turning: (i64, i64),
}

impl Frame {
    pub(in super::super) fn new(group: &Group, block: layout::Rotation) -> Self {
        let radius = i64::from(group.half_width) + 2 * 1024;
        let left = if group.path.points.last() == Some(&group.destination) {
            (group.path.end() - group.progress).clamp(0, radius)
        } else {
            radius
        };
        Self {
            anchor: group.anchor,
            progress: group.progress,
            block,
            turning: (left, radius),
        }
    }

    /// Where the man with `offset` belongs; `cursor` is a piece of the road
    /// near him.
    pub(in super::super) fn place(
        &self,
        road: &path::Path,
        offset: WorldPosition,
        mut cursor: usize,
    ) -> WorldPosition {
        let turned = self.block.oriented(self.anchor, offset);
        if road.points.len() < 2 {
            return turned;
        }
        let along = self.progress + i64::from(offset.y);
        let (point, heading) = road.corridor_point(along, &mut cursor);
        let place = layout::oriented(point, WorldPosition::new(offset.x, 0), heading);
        let (left, radius) = self.turning;
        let mix = |a: i32, b: i32| (i64::from(a) + i64::from(b - a) * left / radius) as i32;
        WorldPosition::new(mix(turned.x, place.x), mix(turned.y, place.y))
    }
}

impl GameWorld {
    /// Puts every member on the road from where he stands: how far along it,
    /// and how far beside it. The ranks form from there, so the first step of
    /// an order leads nobody back to the middle of the army.
    pub(in super::super) fn join_road(&self, group: &mut Group) {
        let road = group.path.points.len() >= 2;
        let formed = group.packing_files >= group.members.len();
        for member in &mut group.members {
            self.group_work.members(1);
            let position = self.units[self.lookup[&member.id]].state.position;
            let along = group.progress + i64::from(member.start_offset.y);
            member.cursor = group.path.cursor_at(along);
            member.progress = if road {
                group.path.relocate(position, &mut member.cursor)
            } else {
                along
            };
            member.detour_progress = member.progress;
            if road && formed {
                let mut at = member.cursor;
                let (point, heading) = group.path.corridor_point(member.progress, &mut at);
                member.start_offset = WorldPosition::new(
                    slots::start_offset(heading, point, position).x,
                    (member.progress - group.progress) as i32,
                );
            }
        }
        if road && formed {
            group.form_start = group.progress;
            group.form_distance = group.forming_distance();
        }
    }
}
