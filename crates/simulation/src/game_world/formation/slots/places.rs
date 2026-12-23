//! Turns the slots of a laid out block into places on the actual ground.
use super::*;

/// Places already given, by tile.
type Given = BTreeMap<TileCoord, Vec<(WorldPosition, i32)>>;

impl GameWorld {
    /// Members whose own slot is usable keep it. Only then do the others get
    /// ground: beside their slot, or else around the goal. Served in one
    /// round, a blocked flank took the open slots of the comrades after it.
    pub(super) fn give_places(
        &self,
        group: &mut Group,
        assignments: Vec<(usize, WorldPosition)>,
        largest: UnitKind,
    ) {
        let count = group.members.len();
        let goal_at = group.destination;
        let mut given = Given::new();
        let mut displaced = Vec::new();
        for (at, offset) in assignments {
            self.group_work.members(1);
            let kind = self.units[self.lookup[&group.members[at].id]].state.kind;
            let desired = layout::oriented(goal_at, offset, group.heading);
            // A slot beyond water or a wall that cuts it off from the
            // destination would send its member on a long detour: pull it
            // back along the line to the last point it can reach directly.
            let base = self.slot_reach(kind, goal_at, desired);
            if base == desired && self.place_free(kind, base, &given) {
                self.give_place(group, at, offset, base, &mut given);
            } else {
                displaced.push((at, offset, kind, base));
            }
        }
        let mut overflow = overflow::Overflow::new(largest, goal_at.tile_floor());
        for (at, offset, kind, base) in displaced {
            let place = SLOT_SHIFTS
                .iter()
                .map(|&(x, y)| WorldPosition::new(base.x + x * 1024, base.y + y * 1024))
                .find(|&point| {
                    // A clipped ray needs retesting at its new sample spacing.
                    self.place_free(kind, point, &given)
                        && self.slot_reach(kind, goal_at, point) == point
                })
                .or_else(|| {
                    let free = |point| self.place_free(kind, point, &given);
                    let place = overflow.next(self, count, free);
                    self.group_work.overflow(u64::from(place.is_some()));
                    place
                });
            self.give_place(group, at, offset, place.unwrap_or(base), &mut given);
        }
    }

    fn place_free(&self, kind: UnitKind, point: WorldPosition, given: &Given) -> bool {
        let tile = point.tile_floor();
        let radius = kind.collision_radius();
        self.static_clearance(kind, tile) > 0
            && self.body_position_clear(kind, point)
            && (-1..=1).all(|dy| {
                (-1..=1).all(|dx| {
                    given
                        .get(&TileCoord::new(tile.x + dx, tile.y + dy))
                        .is_none_or(|places| {
                            places.iter().all(|&(other, other_radius)| {
                                path::squared(point, other)
                                    >= i64::from(radius + other_radius + 8).pow(2)
                            })
                        })
                })
            })
    }

    fn give_place(
        &self,
        group: &mut Group,
        at: usize,
        offset: WorldPosition,
        place: WorldPosition,
        given: &mut Given,
    ) {
        let member = &mut group.members[at];
        let unit = self.units[self.lookup[&member.id]].state;
        member.offset = offset;
        member.goal = place;
        member.stalled = 0;
        member.remaining = i64::MAX;
        member.blocked = 0;
        member.start_offset = start_offset(group.travel_heading, group.anchor, unit.position);
        member.carry = 0;
        member.arrived = false;
        member.detached = false;
        member.following_corridor = false;
        given
            .entry(place.tile_floor())
            .or_default()
            .push((place, unit.kind.collision_radius()));
    }
}
