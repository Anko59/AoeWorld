//! Placing an arrived group on its final slots (split from `group_ride`).
use super::group_ride::{Refusal, include_tile};
use super::landing::Taken;
use super::*;

impl GameWorld {
    /// Sets each unarrived member on its final slot, arrived and idle. False,
    /// with nothing moved, when a slot is refused: the group then steers.
    pub(in crate::game_world::formation) fn place_arrived_group(
        &mut self,
        leader: EntityId,
        changed: &mut Vec<EntityId>,
    ) -> bool {
        self.place_arrived_on(leader, changed, &mut slots::Grounds::default())
    }

    /// `place_arrived_group` for one of several groups: `grounds` is what the
    /// ones before it found around their goals.
    pub(super) fn place_arrived_on(
        &mut self,
        leader: EntityId,
        changed: &mut Vec<EntityId>,
        grounds: &mut slots::Grounds,
    ) -> bool {
        self.renew_taken_places(leader, grounds);
        let Some(group) = self.formations.get(&leader) else {
            return false;
        };
        let anchor = group.anchor.tile_floor();
        let mut landing = TileRect::from_xywh(anchor.x, anchor.y, 1, 1);
        let mut moves = Vec::with_capacity(group.members.len());
        let mut taken = Taken::default();
        let mut reserved = false;
        // Terrain and building landings, counted once the group has landed.
        let mut beside = [0_u64; 2];
        for (at, member) in group.members.iter().enumerate() {
            if member.arrived {
                continue;
            }
            let Some(&index) = self.lookup.get(&member.id) else {
                return false;
            };
            let kind = self.units[index].state.kind;
            let mut goal = member.goal;
            let reason = if self.near_deck(goal) {
                Some(Refusal::Deck)
            } else if !self.body_position_clear(kind, goal) {
                Some(Refusal::Terrain)
            } else if !self.building_step_clear(goal.tile_floor(), goal.tile_floor()) {
                Some(Refusal::Building)
            } else {
                None
            };
            if let Some(reason) = reason {
                let column = group.column_since.is_some();
                if column && !reserved {
                    // A displaced flank cannot take the open slots of the
                    // ranks still to land. File them once, only on refusal.
                    for other in &group.members[at + 1..] {
                        taken.push(other.goal);
                    }
                    reserved = true;
                }
                let adjacent = if matches!(reason, Refusal::Terrain | Refusal::Building) {
                    beside[reason as usize - Refusal::Terrain as usize] += 1;
                    self.beside_final_slot(kind, goal, group.destination, &taken)
                } else if column {
                    None
                } else {
                    self.ride_refusals[reason as usize] += 1;
                    return false;
                };
                let centre = column.then_some(group.destination);
                let Some(place) =
                    adjacent.or_else(|| self.blocked_flank(index, goal, centre, &taken))
                else {
                    // Tactical members still have detour and detach (#1789).
                    self.ride_refusals[reason as usize] += 1;
                    return false;
                };
                goal = place;
            }
            include_tile(&mut landing, self.units[index].state.position.tile_floor());
            include_tile(&mut landing, goal.tile_floor());
            taken.push(goal);
            moves.push((at, index, goal));
        }
        // Never land among enemies at the final slots: steer there and fight.
        let player = self.units[self.lookup[&leader]].state.player;
        // An unseen march looked at the start of its turn and fights from there.
        if group.column_since.is_none()
            && let Err(reason) = self.clear_of_contact(group, landing, player)
        {
            self.ride_refusals[reason as usize] += 1;
            return false;
        }
        // These two rows count members set beside their slot, not refusals.
        self.ride_refusals[Refusal::Terrain as usize] += beside[0];
        self.ride_refusals[Refusal::Building as usize] += beside[1];
        let Some(group) = self.formations.get_mut(&leader) else {
            return false;
        };
        let facing = group.facing;
        let end = group.path.end();
        for &(at, _, goal) in &moves {
            let member = &mut group.members[at];
            member.arrived = true;
            member.progress = end;
            member.target_progress = end;
            member.target = goal;
            member.center = goal;
            member.ideal = goal;
            member.carry = 0;
            member.blocked = 0;
            member.stalled = 0;
        }
        for (_, index, goal) in moves {
            let before = self.units[index].state;
            self.formations.arrivals += 1 + u64::from(self.ranks.count(before.id));
            let previous_tile = before.position.tile_floor();
            let stored = &mut self.units[index];
            stored.state.previous_position = before.position;
            stored.state.position = goal;
            stored.state.facing = facing;
            stored.state.moving = false;
            stored.state.task = UnitTask::Idle;
            let after = stored.state;
            self.track_unit_step(after.id, previous_tile, &after);
            let bucket = ChunkCoord::from_position(goal);
            if self.units[index].bucket != bucket {
                self.move_bucket(index, bucket);
            }
            if previous_tile != goal.tile_floor() {
                self.update_unit_vision(after.id);
            }
            changed.push(after.id);
        }
        true
    }

    /// The straight line from a member's old position can end at a wall
    /// far back along the road. A column has also paid the march to its
    /// centre. Take the better of the two approaches to its blocked flank.
    fn blocked_flank(
        &self,
        index: usize,
        goal: WorldPosition,
        centre: Option<WorldPosition>,
        taken: &Taken,
    ) -> Option<WorldPosition> {
        let unit = self.units[index].state;
        let toward = |from| {
            self.partway_landing(unit.kind, (from, goal), i64::MAX, taken)
                .map(|(to, _)| to)
        };
        let direct = toward(unit.position);
        let Some(centre) = centre else {
            return direct;
        };
        let best = direct.unwrap_or(unit.position);
        if self.near_deck(centre) || !self.interaction_static_clear(unit.kind, centre) {
            return Some(best);
        }
        let nearer = |&at: &WorldPosition| {
            path::squared(at, goal) < path::squared(best, goal)
                && !self.position_occupied(index, at, false)
        };
        Some(
            toward(centre)
                .filter(nearer)
                .or_else(|| {
                    self.beside_final_slot(unit.kind, centre, centre, taken)
                        .filter(nearer)
                })
                .unwrap_or(best),
        )
    }
}
