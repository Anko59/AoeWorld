//! Slot assignment belongs to orders, never to the tick or arrival loop.
use super::*;

mod overflow;

/// Formation band from the unit's own stats, so every roster unit lands in
/// the right band: melee in front, ranged behind, siege and healers last.
/// Artillery is told apart by its dead zone, which no research changes, so
/// a fully upgraded archer stays with the ranged line.
pub(super) fn class_of(stats: &UnitCombat) -> u8 {
    if stats.kind == UnitKind::Monk || stats.kind.is_siege() || stats.min_range > 0 {
        2
    } else {
        u8::from(stats.range > MELEE_RANGE)
    }
}

/// Melee units reach one tile.
const MELEE_RANGE: u8 = 1;

/// All shifts within two tiles, ordered by squared distance, then x and y.
/// The first feasible slot wins even when the original ray was clipped.
pub(super) const SLOT_SHIFTS: [(i32, i32); 25] = [
    (0, 0),
    (-1, 0),
    (0, -1),
    (0, 1),
    (1, 0),
    (-1, -1),
    (-1, 1),
    (1, -1),
    (1, 1),
    (-2, 0),
    (0, -2),
    (0, 2),
    (2, 0),
    (-2, -1),
    (-2, 1),
    (-1, -2),
    (-1, 2),
    (1, -2),
    (1, 2),
    (2, -1),
    (2, 1),
    (-2, -2),
    (-2, 2),
    (2, -2),
    (2, 2),
];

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
            let packed = packed(member.rank, count, self.packing_files, self.narrow_gap);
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

    pub(super) fn tight_destination(&self) -> bool {
        self.slots_tight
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
        let left = self.members.iter().map(|m| m.offset.x).min().unwrap_or(0);
        self.slots_tight = self
            .members
            .iter()
            .any(|m| m.offset.x > left && m.offset.x - left < self.gap - 2);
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
        // A destination already laid out in tight files still needs the
        // original packing phase: its forming blend can be wider than those
        // final offsets, even when the offsets themselves fit the passage.
        if group.tight_destination() {
            return false;
        }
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

    /// Against an owned building the front rank can often stand on the
    /// marker. Keep the line across the courtyard instead of stretching
    /// narrow files all the way back through the base.
    fn align_muster_front(
        &self,
        group: &Group,
        slots: &mut [WorldPosition],
        largest: UnitKind,
    ) -> bool {
        let owner = self.units[self.lookup[&group.members[0].id]].state.player;
        let tile = group.destination.tile_floor();
        if !group.attack_move
            || !crate::game_world::economy::placement::perimeter(TileRect::from_xywh(
                tile.x, tile.y, 1, 1,
            ))
            .into_iter()
            .any(|t| self.muster_site(owner, t).is_some())
        {
            return false;
        }
        let front = slots.iter().map(|p| p.y).max().unwrap_or(0);
        if !slots.iter().all(|p| {
            let offset = WorldPosition::new(p.x, p.y - front);
            let at = layout::oriented(group.destination, offset, group.heading);
            self.static_clearance(largest, at.tile_floor()) > 0
                && self.body_position_clear(largest, at)
        }) {
            return false;
        }
        for slot in slots {
            slot.y -= front;
        }
        true
    }

    pub(super) fn layout_group_slots(&self, group: &mut Group) {
        group.long_files = false;
        let count = group.members.len();
        let mut slots = layout::slots(group.form, count)
            .into_iter()
            .map(|p| WorldPosition::new(p.x * group.gap / 1040, p.y * group.gap / 1040))
            .collect::<Vec<_>>();
        let clearance = self.static_clearance(UnitKind::Militia, group.destination.tile_floor());
        let half_width = slots.iter().map(|p| p.x.abs()).max().unwrap_or(0) + group.gap / 2;
        let largest = group
            .members
            .iter()
            .map(|m| self.units[self.lookup[&m.id]].state.kind)
            .max_by_key(|kind| kind.collision_radius())
            .unwrap_or(UnitKind::Militia);
        let files = (i32::from(clearance) * 1024 / group.narrow_gap).max(1) as usize;
        // Files longer than four fronts of the ordinary block are no shape
        // but a thread across the country: a large army keeps its block, and
        // members without open ground there stand around it.
        let threads = count > 64 * files * files;
        // Circular clearance also sees obstacles ahead/behind (including the
        // map edge). Keep the full, passable destination block in that case:
        // tight marching files leave no room to pass an already arrived row.
        if clearance < 15
            && i32::from(clearance) * 512 < half_width
            && slots.iter().any(|&offset| {
                !self.body_position_clear(
                    largest,
                    layout::oriented(group.destination, offset, group.heading),
                )
            })
            && !self.align_muster_front(group, &mut slots, largest)
            && !threads
        {
            slots = (0..count)
                .map(|rank| packed(rank, count, files, group.narrow_gap))
                .collect();
            // Rows past an obstacle ahead of the goal (a forest edge) would
            // collapse onto the goal tile: move the block back, a row at a
            // time, until every row ahead of the goal stands on open ground.
            let ahead = slots.iter().map(|p| p.y).max().unwrap_or(0);
            let mut back = 0;
            while back < ahead
                && slots.iter().any(|&offset| {
                    let offset = WorldPosition::new(offset.x, offset.y - back);
                    offset.y > 0
                        && !self.body_position_clear(
                            largest,
                            layout::oriented(group.destination, offset, group.heading),
                        )
                })
            {
                back += group.narrow_gap;
            }
            for slot in &mut slots {
                slot.y -= back;
            }
            slots.sort_unstable_by_key(|p| (std::cmp::Reverse(p.y), p.x));
        }
        let bands = group
            .members
            .iter()
            .map(|m| class_of(&self.unit_state_stats(&self.units[self.lookup[&m.id]].state)))
            .collect::<Vec<_>>();
        let assignments = {
            let mut members = (0..count).collect::<Vec<_>>();
            members.sort_unstable_by_key(|&at| {
                let member = &group.members[at];
                let unit = self.units[self.lookup[&member.id]].state;
                let x = i128::from(group.heading.x);
                let y = i128::from(group.heading.y);
                (
                    bands[at],
                    x * i128::from(unit.position.y) - y * i128::from(unit.position.x),
                    std::cmp::Reverse(
                        x * i128::from(unit.position.x) + y * i128::from(unit.position.y),
                    ),
                    member.id,
                )
            });
            if group.form == Formation::Box {
                slots.sort_unstable_by_key(|p| {
                    (
                        std::cmp::Reverse(p.x.abs().max(p.y.abs())),
                        std::cmp::Reverse(p.y),
                        p.x,
                    )
                });
            } else {
                slots.sort_unstable_by_key(|p| (std::cmp::Reverse(p.y), p.x));
            }
            // Allocate class bands first, then lateral files. Preserve facing
            // order inside each file so a late member never has to pass a teammate
            // that already occupies its destination. This replaces arrival swaps.
            let mut assignments = Vec::with_capacity(count);
            let mut start = 0;
            while start < count {
                let role = bands[members[start]];
                let mut end = start + 1;
                while end < count && bands[members[end]] == role {
                    end += 1;
                }
                slots[start..end]
                    .sort_unstable_by_key(|point| (point.x, std::cmp::Reverse(point.y)));
                let mut file = start;
                while file < end {
                    let mut next = file + 1;
                    while next < end && slots[next].x == slots[file].x {
                        next += 1;
                    }
                    members[file..next].sort_unstable_by_key(|&at| {
                        let unit = self.units[self.lookup[&group.members[at].id]].state;
                        (
                            std::cmp::Reverse(
                                i128::from(group.heading.x) * i128::from(unit.position.x)
                                    + i128::from(group.heading.y) * i128::from(unit.position.y),
                            ),
                            unit.id,
                        )
                    });
                    assignments.extend(
                        members[file..next]
                            .iter()
                            .copied()
                            .zip(slots[file..next].iter().copied()),
                    );
                    file = next;
                }
                start = end;
            }
            assignments
        };
        let mut reserved = BTreeMap::<TileCoord, Vec<(WorldPosition, i32)>>::new();
        let mut overflow = overflow::Overflow::new(largest, group.destination.tile_floor());
        for (at, offset) in assignments {
            self.group_work.members(1);
            let member = &mut group.members[at];
            let kind = self.units[self.lookup[&member.id]].state.kind;
            let desired = layout::oriented(group.destination, offset, group.heading);
            let radius = kind.collision_radius();
            let free = |point: WorldPosition| {
                let tile = point.tile_floor();
                self.static_clearance(kind, tile) > 0
                    && self.body_position_clear(kind, point)
                    && (-1..=1).all(|dy| {
                        (-1..=1).all(|dx| {
                            reserved
                                .get(&TileCoord::new(tile.x + dx, tile.y + dy))
                                .is_none_or(|positions| {
                                    positions.iter().all(|&(other, other_radius)| {
                                        path::squared(point, other)
                                            >= i64::from(radius + other_radius + 8).pow(2)
                                    })
                                })
                        })
                    })
            };
            // A slot beyond water or a wall that cuts it off from the
            // destination would send its member on a long detour: pull it
            // back along the line to the last point it can reach directly.
            let base = self.slot_reach(kind, group.destination, desired);
            let goal = SLOT_SHIFTS
                .iter()
                .map(|&(x, y)| WorldPosition::new(base.x + x * 1024, base.y + y * 1024))
                .find(|&point| {
                    // A clipped ray needs retesting at its new sample spacing.
                    free(point)
                        && ((point == base && base == desired)
                            || self.slot_reach(kind, group.destination, point) == point)
                })
                .or_else(|| {
                    let place = overflow.next(self, count, free);
                    self.group_work.overflow(u64::from(place.is_some()));
                    place
                })
                .unwrap_or(base);
            member.offset = offset;
            member.goal = goal;
            member.stalled = 0;
            member.remaining = i64::MAX;
            member.blocked = 0;
            let position = self.units[self.lookup[&member.id]].state.position;
            member.start_offset = start_offset(group.travel_heading, group.anchor, position);
            member.carry = 0;
            member.arrived = false;
            member.detached = false;
            member.following_corridor = false;
            reserved
                .entry(goal.tile_floor())
                .or_default()
                .push((goal, radius));
        }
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
}

impl GameWorld {
    /// The farthest point on the straight line from `from` toward `to` that
    /// `kind` reaches through crossable tiles (sampled every half tile).
    fn slot_reach(&self, kind: UnitKind, from: WorldPosition, to: WorldPosition) -> WorldPosition {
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
