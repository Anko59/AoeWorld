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

/// How much slower than the march a man shifts inside his army while it forms
/// its ranks, and while it forms the files of a narrow place.
const RANKS_FORM: i64 = 4;
pub(super) const FILES_FORM: i64 = 2;

/// Where a man is on his way from `start` to `end` when the army has marched
/// `forming` of the `distance` over which it forms. Everybody shifts at the
/// same pace, faster only where the way is short. If all arrived together
/// instead, ranks that change places would all cross the middle at once.
fn shifted(
    start: WorldPosition,
    end: WorldPosition,
    forming: i64,
    distance: i64,
    slower: i64,
) -> WorldPosition {
    if forming >= distance {
        return end;
    }
    let shift = path::distance(start, end).max(1);
    let gone = (forming / slower)
        .max(shift * forming / distance)
        .min(shift);
    let blend = |a: i32, b: i32| (i64::from(a) + i64::from(b - a) * gone / shift) as i32;
    WorldPosition::new(blend(start.x, end.x), blend(start.y, end.y))
}

impl Group {
    /// The offset from the anchor that steering aims `member` at now: on his
    /// way from where he stood to his file when packed, else to his rank.
    pub(super) fn slot_offset(&self, member: &Member) -> WorldPosition {
        let packed = self.packing_files < self.members.len();
        let end = if packed {
            self.file_slot(member.rank)
        } else {
            member.offset
        };
        if packed && !self.long_files {
            return end;
        }
        let forming = (self.progress - self.form_start).clamp(0, self.form_distance);
        let slower = if packed { FILES_FORM } else { RANKS_FORM };
        shifted(
            member.start_offset,
            end,
            forming,
            self.form_distance,
            slower,
        )
    }

    /// The place of `rank` in the files of a narrow place.
    pub(super) fn file_slot(&self, rank: usize) -> WorldPosition {
        let slot = packed(rank, self.members.len(), self.packing_files, self.gap);
        WorldPosition::new(slot.x, slot.y - self.column_back)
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

    /// The way over which the ranks form: `RANKS_FORM` times the farthest
    /// shift, and at most half of the way to the goal.
    pub(super) fn forming_distance(&self) -> i64 {
        let shifts = self
            .members
            .iter()
            .map(|member| path::distance(member.start_offset, member.offset) * RANKS_FORM);
        let half = path::distance(self.anchor, self.destination) / 2;
        shifts.max().unwrap_or(0).min(half)
    }

    pub(super) fn forget_departures(&mut self) {
        self.long_files &= self.members.len() > 32;
        self.packing_files = self.members.len();
        self.column_back = 0;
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

/// The least way from one row to the next in a narrow place. The files stand as
/// close as in the block, so there are more of them, but a column with rows as
/// tight as that has no room to stop and its men walk into each other.
const COLUMN_ROW: i32 = 640;

pub(super) fn row_gap(gap: i32) -> i32 {
    gap.max(COLUMN_ROW)
}

pub(super) fn packed(rank: usize, count: usize, files: usize, gap: i32) -> WorldPosition {
    let rows = count.div_ceil(files.max(1));
    let file = rank / rows;
    let row = rank % rows;
    WorldPosition::new(
        (2 * file as i32 - (files as i32 - 1)) * gap / 2,
        ((rows as i32 - 1) - 2 * row as i32) * row_gap(gap) / 2,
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

    pub(super) fn assign_group_slots(&self, group: &mut Group) {
        self.layout_group_slots(group);
        self.join_road(group);
    }

    pub(super) fn layout_group_slots(&self, group: &mut Group) {
        group.long_files = false;
        let who = (0..group.members.len()).collect::<Vec<_>>();
        let largest = self.widest_kind(group.members.iter().map(|m| &m.id));
        let (given, mut grounds) = (places::Given::new(), Grounds::default());
        let ground = overflow::Overflow::new(largest, group.destination.tile_floor());
        let slots = if group.form == Formation::Line {
            self.thin_files(group)
                .unwrap_or_else(|| self.dense_ranks(group, &who, &given, &ground, &mut grounds))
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
        group.form_distance = group.forming_distance();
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

    #[test]
    fn ranks_that_change_places_do_not_all_cross_at_once() {
        // Ten ranks a tile apart turn about and close up to half a tile.
        let ranks = (0..10).map(|n| {
            let at = 2 * n - 9;
            (
                WorldPosition::new(0, 512 * at),
                WorldPosition::new(0, -256 * at),
            )
        });
        let ranks = ranks.collect::<Vec<_>>();
        let farthest = 9 * 768;
        let distance = farthest * RANKS_FORM;
        for forming in (0..=distance).step_by(256) {
            let at = |&(start, end)| shifted(start, end, forming, distance, RANKS_FORM).y;
            let middle = ranks.iter().map(at).filter(|y| y.abs() < 200).count();
            assert!(
                middle <= 2,
                "{middle} of 10 ranks in the middle at {forming}"
            );
        }
        let (start, end) = ranks[9];
        assert_eq!(shifted(start, end, distance, distance, RANKS_FORM), end);
        assert_eq!(shifted(start, end, 0, distance, RANKS_FORM), start);
        // On a short way everybody is still in his place at its end.
        let near = shifted(start, end, 999, 1_000, RANKS_FORM);
        assert!((near.y - end.y).abs() < 10, "{near:?}");
        assert_eq!(shifted(start, end, 0, 0, RANKS_FORM), end);
    }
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
