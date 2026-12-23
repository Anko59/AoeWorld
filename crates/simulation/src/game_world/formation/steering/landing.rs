//! Where an unwatched member may land (#1524 W1). A refused placement makes
//! its whole group steer every member for a ride turn, and it was refused
//! again on the next: 80% of the steering members on the asia14 replay. The
//! open-ground test judges each tile crossed (`ride_segment_clear`), a final
//! slot in a wood is taken beside it (`beside_final_slot`), a member that
//! cannot reach its slot this turn walks part of the way (`partway_landing`)
//! while its group rides on, and one walled in re-forms (`rejoin_landing`).
use super::*;

/// Bodies closer than this to another member's landing are refused (half a
/// tile: two neighbouring slots are 1,040 apart).
const APART: i64 = 512;
/// Tile rings searched round a refused final slot.
const BESIDE_RINGS: i32 = 2;

impl GameWorld {
    /// A clear tile centre beside a refused final slot `goal`, nearest ring
    /// first, on the formation's side of any wall (a straight step from the
    /// group's `centre`) and clear of `taken`.
    pub(super) fn beside_final_slot(
        &self,
        kind: crate::UnitKind,
        goal: WorldPosition,
        centre: WorldPosition,
        taken: impl Iterator<Item = WorldPosition> + Clone,
    ) -> Option<WorldPosition> {
        let tile = goal.tile_floor();
        (1..=BESIDE_RINGS)
            .flat_map(|ring| {
                (-ring..=ring).flat_map(move |dy| {
                    (-ring..=ring)
                        .filter(move |dx| dx.abs() == ring || dy.abs() == ring)
                        .map(move |dx| TileCoord::new(tile.x + dx, tile.y + dy))
                })
            })
            .filter_map(|at| WorldPosition::from_tile_center(at).ok())
            .find(|&to| {
                !self.near_deck(to)
                    && self.body_position_clear(kind, to)
                    && self.building_step_clear(to.tile_floor(), to.tile_floor())
                    && self.ride_segment_clear(kind, centre, to)
                    && apart(to, taken.clone())
            })
    }

    /// Whether nothing but open ground lies between `from` and `to`: each
    /// neighbouring pair of tiles the segment crosses is a clear step. A
    /// step test alone judges neighbouring tiles only: it refused every
    /// landing two tiles or more from a member (`segment`, 160 groups a
    /// tick on the asia14 replay), on open ground as in a wood.
    pub(super) fn ride_segment_clear(
        &self,
        kind: crate::UnitKind,
        from: WorldPosition,
        to: WorldPosition,
    ) -> bool {
        let (a, b) = (from.tile_floor(), to.tile_floor());
        let span = (b.x - a.x).abs().max((b.y - a.y).abs());
        if span <= 1 {
            return matches!(self.unit_position_step_clear(kind, from, to), Ok(true));
        }
        // One more step than tiles spanned: no step crosses two tiles.
        let steps = i64::from(span) + 1;
        let (dx, dy) = (i64::from(to.x - from.x), i64::from(to.y - from.y));
        let mut previous = a;
        (1..=steps).all(|k| {
            let at = WorldPosition::new(
                from.x + (dx * k / steps) as i32,
                from.y + (dy * k / steps) as i32,
            )
            .tile_floor();
            let clear =
                at == previous || matches!(self.unit_step_clear(kind, previous, at), Ok(true));
            previous = at;
            clear
        })
    }

    /// Whether a member at `unit` may be set on `to`: no further than it
    /// can walk in a turn (`reach`), its body fits there, and nothing but
    /// open ground lies between.
    pub(super) fn slot_landing_clear(
        &self,
        unit: crate::GameUnit,
        to: WorldPosition,
        reach: i64,
    ) -> bool {
        path::distance(unit.position, to) <= reach
            && self.body_position_clear(unit.kind, to)
            && self.ride_segment_clear(unit.kind, unit.position, to)
            && self.building_step_clear(unit.position.tile_floor(), to.tile_floor())
    }

    /// Where a member that cannot land on its `slot` this turn goes: part
    /// of the way towards it, or towards the path `point` when its slot side
    /// is sealed, with its progress (the share of the way to `progress`)
    /// and cursor along the path. None when it cannot leave where it stands.
    pub(super) fn short_landing(
        &self,
        group: &Group,
        member: &Member,
        (slot, point, progress): (WorldPosition, WorldPosition, i64),
        reach: i64,
        taken: impl Iterator<Item = WorldPosition> + Clone,
    ) -> Option<(WorldPosition, i64, usize)> {
        let unit = self.units[self.lookup[&member.id]].state;
        let (to, share) = self
            .partway_landing(unit.kind, (unit.position, slot), reach, taken.clone())
            .or_else(|| self.partway_landing(unit.kind, (unit.position, point), reach, taken))?;
        let progress = member.progress + (progress - member.progress) * share / 1024;
        let mut cursor = member.cursor;
        group.path.point(progress, &mut cursor);
        Some((to, progress, cursor))
    }

    /// Where a walled-in member re-forms with its group: on its `slot`, or
    /// beside it on the side of the path `point`.
    pub(super) fn rejoin_landing(
        &self,
        kind: crate::UnitKind,
        slot: WorldPosition,
        point: WorldPosition,
        taken: impl Iterator<Item = WorldPosition> + Clone,
    ) -> Option<WorldPosition> {
        let open = self.body_position_clear(kind, slot)
            && self.building_step_clear(slot.tile_floor(), slot.tile_floor())
            && self.ride_segment_clear(kind, point, slot);
        if open && apart(slot, taken.clone()) {
            Some(slot)
        } else {
            self.beside_final_slot(kind, slot, point, taken)
        }
    }

    /// The furthest point a member at `from` walks straight towards `to`
    /// within `reach`: each tile it crosses a clear step, its body clear
    /// where it stops and apart from the landings `taken`. With the share of
    /// the way to `to` it covered, in 1/1024ths. None when it cannot leave
    /// where it stands.
    pub(super) fn partway_landing(
        &self,
        kind: crate::UnitKind,
        (from, to): (WorldPosition, WorldPosition),
        reach: i64,
        taken: impl Iterator<Item = WorldPosition> + Clone,
    ) -> Option<(WorldPosition, i64)> {
        let total = path::distance(from, to);
        if total == 0 || reach <= 0 {
            return None;
        }
        let go = reach.min(total);
        let (dx, dy) = (i64::from(to.x - from.x), i64::from(to.y - from.y));
        let (dx, dy) = if go == total {
            (dx, dy)
        } else {
            (dx * go / total, dy * go / total)
        };
        let end = WorldPosition::new(from.x + dx as i32, from.y + dy as i32);
        let (a, b) = (from.tile_floor(), end.tile_floor());
        // One more step than tiles spanned: no step crosses two tiles.
        let steps = i64::from((b.x - a.x).abs().max((b.y - a.y).abs())) + 1;
        let mut previous = a;
        let point = |k: i64| {
            WorldPosition::new(
                from.x + (dx * k / steps) as i32,
                from.y + (dy * k / steps) as i32,
            )
        };
        let mut reached = 0;
        for k in 1..=steps {
            let at = if k == steps { end } else { point(k) };
            let tile = at.tile_floor();
            if tile != previous
                && !(matches!(self.unit_step_clear(kind, previous, tile), Ok(true))
                    && self.building_step_clear(previous, tile))
            {
                break;
            }
            previous = tile;
            reached = k;
        }
        // Only the endpoint needs a body and spacing test. Work backwards
        // over the reachable prefix so the furthest eligible sample wins.
        for k in (1..=reached).rev() {
            let at = if k == steps { end } else { point(k) };
            if !self.near_deck(at) && self.body_position_clear(kind, at) && apart(at, taken.clone())
            {
                return Some((at, go * k / steps * 1024 / total));
            }
        }
        None
    }
}

fn apart(to: WorldPosition, mut taken: impl Iterator<Item = WorldPosition>) -> bool {
    taken.all(|other| path::squared(other, to) >= APART * APART)
}

impl GameWorld {
    /// A column advances at its slowest member's pace. Give each body the
    /// same catch-up speed and blocked-slot recovery as a riding rank.
    /// A member held back for a whole turn can rejoin on the next. If
    /// nobody can move, send the whole group back to tactical navigation.
    pub(super) fn column_landings(
        &self,
        g: &Group,
        at: WorldPosition,
        elapsed: u64,
    ) -> Option<Vec<super::group_ride::RideMove>> {
        let mut moves: Vec<super::group_ride::RideMove> = Vec::with_capacity(g.members.len());
        let mut speeds = self.member_speeds();
        let mut any = false;
        for m in &g.members {
            let i = self.lookup[&m.id];
            let u = &self.units[i].state;
            let target = WorldPosition::new(
                at.x.saturating_add(m.goal.x - g.destination.x),
                at.y.saturating_add(m.goal.y - g.destination.y),
            );
            let own = self.road_speed(u.kind, u.position, speeds(u.kind, u.player));
            let speed = matched_speed(g.speed, own);
            let reach = (u128::from(elapsed) * u128::from(speed) / u128::from(FRACTION)) as i64;
            let to = if u.position == target {
                target
            } else {
                self.partway_landing(u.kind, (u.position, target), reach, std::iter::empty())
                    .or_else(|| {
                        self.partway_landing(u.kind, (u.position, at), reach, std::iter::empty())
                    })
                    .map(|(p, _)| p)
                    .or_else(|| {
                        (m.blocked > 0)
                            .then(|| {
                                self.rejoin_landing(
                                    u.kind,
                                    target,
                                    at,
                                    moves.iter().map(|&(_, to, ..)| to),
                                )
                            })
                            .flatten()
                    })
                    .unwrap_or(u.position)
            };
            // One that would come into view stops short of it.
            let to = if self.watched_tile(to.tile_floor()) {
                u.position
            } else {
                to
            };
            any |= to != u.position;
            moves.push((i, to, 0, 0, to == u.position && to != target));
        }
        if !any {
            return None;
        }
        Some(moves)
    }
}
