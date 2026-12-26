//! Slot assignment belongs to orders, never to the tick or arrival loop.
use super::*;

mod overflow;
mod places;
mod ranks;
pub(super) use overflow::Grounds;

/// Formation band from the unit's own stats, so every roster unit lands in
/// the right band: melee in front, ranged behind, siege and healers last.
/// Artillery is told apart by its dead zone, which no research changes, so
/// a fully upgraded archer stays with the ranged line.
pub(super) fn class_of(stats: &UnitCombat) -> u8 {
    if matches!(stats.kind, UnitKind::Monk | UnitKind::Engineer)
        || stats.kind.is_siege()
        || stats.min_range > 0
    {
        2
    } else {
        u8::from(stats.range > MELEE_RANGE)
    }
}

/// Melee units reach one tile.
const MELEE_RANGE: u8 = 1;

impl Group {
    /// The offset from the anchor that steering aims `member` at now: its
    /// file slot when packed, blended from where it stood while forming.
    pub(super) fn slot_offset(&self, member: &Member) -> WorldPosition {
        let forming = (self.progress - self.form_start).clamp(0, self.form_distance);
        let blend = |start: i32, end: i32| {
            if self.form_distance == 0 {
                end
            } else {
                (i64::from(start) + i64::from(end - start) * forming / self.form_distance) as i32
            }
        };
        let count = self.members.len();
        let end = if self.packing_files < count {
            let packed = packed(member.rank, count, self.packing_files, self.gap);
            if !self.long_files {
                return packed;
            }
            packed
        } else {
            member.offset
        };
        WorldPosition::new(
            blend(member.start_offset.x, end.x),
            blend(member.start_offset.y, end.y),
        )
    }

    /// Members always stay in canonical id order. Dense armies need one
    /// indexed read; sparse selections and departures use binary search.
    pub(crate) fn member_index(&self, id: EntityId) -> Option<usize> {
        let first = self.members.first()?.id.0;
        if let Some(at) = id.0.checked_sub(first).map(|n| n as usize)
            && self.members.get(at).is_some_and(|member| member.id == id)
        {
            return Some(at);
        }
        self.members
            .binary_search_by_key(&id, |member| member.id)
            .ok()
    }

    pub(super) fn forget_departures(&mut self) {
        self.long_files &= self.members.len() > 32;
        self.packing_files = self.members.len();
        let mut order = (0..self.members.len()).collect::<Vec<_>>();
        order.sort_unstable_by_key(|&at| {
            let member = &self.members[at];
            (
                member.offset.x,
                std::cmp::Reverse(member.offset.y),
                member.id,
            )
        });
        for (rank, at) in order.into_iter().enumerate() {
            self.members[at].rank = rank;
        }
    }
}

/// Where `position` lies about `anchor`: across the march, then along it.
pub(super) fn start_offset(
    heading: WorldPosition,
    anchor: WorldPosition,
    position: WorldPosition,
) -> WorldPosition {
    let (x, y) = (i64::from(heading.x), i64::from(heading.y));
    let span = (x * x + y * y).isqrt().max(1);
    let (dx, dy) = (
        i64::from(position.x - anchor.x),
        i64::from(position.y - anchor.y),
    );
    WorldPosition::new(
        ((-y * dx + x * dy) / span) as i32,
        ((dx * x + dy * y) / span) as i32,
    )
}

pub(super) fn packed(rank: usize, count: usize, files: usize, gap: i32) -> WorldPosition {
    let rows = count.div_ceil(files.max(1));
    let file = rank / rows;
    let row = rank % rows;
    WorldPosition::new(
        (2 * file as i32 - (files as i32 - 1)) * gap / 2,
        ((rows as i32 - 1) - 2 * row as i32) * gap / 2,
    )
}

impl GameWorld {
    pub(super) fn formation_layout_clear(&self, group: &Group, heading: WorldPosition) -> bool {
        let rotation = layout::Rotation::new(heading);
        let mut cursor = group.path_cursor;
        let look = 8 * 1024 + i64::from(group.half_width);
        let (behind, _) = group
            .path
            .point((group.progress - look).max(0), &mut cursor);
        let (ahead, _) = group
            .path
            .point((group.progress + look).min(group.path.end()), &mut cursor);
        group
            .members
            .iter()
            .filter(|m| !m.detached && !m.arrived)
            .all(|m| {
                self.group_work.members(1);
                let unit = self.units[self.lookup[&m.id]].state;
                self.body_step_clear(
                    unit.kind,
                    rotation.oriented(behind, m.offset),
                    rotation.oriented(ahead, m.offset),
                ) && self.body_step_clear(
                    unit.kind,
                    unit.position,
                    path::step(
                        unit.position,
                        rotation.oriented(group.anchor, m.offset),
                        2 * 1024,
                    ),
                )
            })
    }

    /// Each member's place along the group's path, from where it stands.
    /// `start_offset.y` is its distance along the heading from the anchor.
    pub(super) fn project_members(&self, group: &mut Group) {
        for at in 0..group.members.len() {
            self.project_member(group, at);
        }
    }

    pub(super) fn project_member(&self, group: &mut Group, at: usize) {
        let member = &mut group.members[at];
        let position = self.units[self.lookup[&member.id]].state.position;
        let along = i64::from(member.start_offset.y);
        member.cursor = group.path.cursor_at(group.progress + along);
        member.progress = group.path.project(position, &mut member.cursor);
        member.detour_progress = member.progress;
    }

    pub(super) fn assign_group_slots(&self, group: &mut Group) {
        self.layout_group_slots(group);
        self.project_members(group);
    }

    pub(super) fn layout_group_slots(&self, group: &mut Group) {
        group.long_files = false;
        let who = (0..group.members.len()).collect::<Vec<_>>();
        let largest = self.widest_kind(group.members.iter().map(|m| &m.id));
        let (given, mut grounds) = (places::Given::new(), Grounds::default());
        let ground = overflow::Overflow::new(largest, group.destination.tile_floor());
        let slots = if group.form == Formation::Line {
            self.dense_ranks(group, &who, &given, &ground, &mut grounds)
        } else {
            let mut slots = layout::slots(group.form, who.len())
                .into_iter()
                .map(|p| WorldPosition::new(p.x * group.gap / 1040, p.y * group.gap / 1040))
                .map(|offset| (offset, false))
                .collect::<Vec<_>>();
            if group.form == Formation::Box {
                slots.sort_unstable_by_key(|(p, _)| {
                    let ring = p.x.abs().max(p.y.abs());
                    (std::cmp::Reverse(ring), std::cmp::Reverse(p.y), p.x)
                });
            } else {
                slots.sort_unstable_by_key(|(p, _)| (std::cmp::Reverse(p.y), p.x));
            }
            slots
        };
        let assignments = self.assign_slots(group, who, slots);
        self.give_places(group, assignments, ground, given, &mut grounds);
        group.forget_departures();
        group.form_start = group.progress;
        group.form_distance = group
            .members
            .iter()
            .map(|member| path::distance(member.start_offset, member.offset) * 4)
            .max()
            .unwrap_or(0)
            .min(path::distance(group.anchor, group.destination) / 2);
        group.half_width = group
            .members
            .iter()
            .map(|m| m.offset.x.abs())
            .max()
            .unwrap_or(0)
            + group.gap / 2;
    }

    /// Hands `slots`, in the order of the bands, to the members `who`: class
    /// bands first, then lateral files. Facing order is kept inside each file,
    /// so a late member never has to pass a comrade who already stands.
    fn assign_slots(
        &self,
        group: &Group,
        mut who: Vec<usize>,
        mut slots: Vec<ranks::Slot>,
    ) -> Vec<(usize, ranks::Slot)> {
        let (x, y) = (i128::from(group.heading.x), i128::from(group.heading.y));
        let count = who.len();
        let bands = group
            .members
            .iter()
            .map(|member| self.band_of(member))
            .collect::<Vec<_>>();
        let ahead = |at: usize| {
            let p = self.units[self.lookup[&group.members[at].id]]
                .state
                .position;
            std::cmp::Reverse(x * i128::from(p.x) + y * i128::from(p.y))
        };
        who.sort_unstable_by_key(|&at| {
            let id = group.members[at].id;
            let p = self.units[self.lookup[&id]].state.position;
            let across = x * i128::from(p.y) - y * i128::from(p.x);
            (bands[at], across, ahead(at), id)
        });
        let mut assignments = Vec::with_capacity(count);
        let mut start = 0;
        while start < count {
            let role = bands[who[start]];
            let mut end = start + 1;
            while end < count && bands[who[end]] == role {
                end += 1;
            }
            slots[start..end].sort_unstable_by_key(|(p, _)| (p.x, std::cmp::Reverse(p.y)));
            let mut file = start;
            while file < end {
                let mut next = file + 1;
                while next < end && slots[next].0.x == slots[file].0.x {
                    next += 1;
                }
                who[file..next].sort_unstable_by_key(|&at| (ahead(at), group.members[at].id));
                let men = who[file..next].iter().copied();
                assignments.extend(men.zip(slots[file..next].iter().copied()));
                file = next;
            }
            start = end;
        }
        assignments
    }
}

impl GameWorld {
    /// The farthest point on the straight line from `from` toward `to` that
    /// `kind` reaches through crossable tiles (sampled every half tile).
    pub(super) fn slot_reach(
        &self,
        kind: UnitKind,
        from: WorldPosition,
        to: WorldPosition,
    ) -> WorldPosition {
        let steps = (path::distance(from, to) / 512).clamp(1, 64);
        let (mut previous, mut reached) = (from.tile_floor(), from);
        for k in 1..=steps {
            self.group_work.collision(1);
            let point = WorldPosition::new(
                from.x + (i64::from(to.x - from.x) * k / steps) as i32,
                from.y + (i64::from(to.y - from.y) * k / steps) as i32,
            );
            let tile = point.tile_floor();
            if tile != previous
                && (!self.unit_step_clear(kind, previous, tile).unwrap_or(false)
                    || !self.building_step_clear(previous, tile))
            {
                return reached;
            }
            (previous, reached) = (tile, point);
        }
        to
    }
}

#[cfg(test)]
mod band_tests {
    use super::*;
    use crate::game_world::combat::UNIT_COMBAT;

    fn stats(kind: UnitKind) -> UnitCombat {
        *UNIT_COMBAT.iter().find(|row| row.kind == kind).unwrap()
    }

    #[test]
    fn upgraded_archers_stay_in_the_ranged_band() {
        let mut archer = stats(UnitKind::Archer);
        archer.range += 3;
        assert_eq!(class_of(&archer), 1);
        assert_eq!(class_of(&stats(UnitKind::Mangonel)), 2);
        assert_eq!(class_of(&stats(UnitKind::Monk)), 2);
    }
}
