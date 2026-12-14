//! Only persistently blocked members ask the fair scheduler for their own
//! route. Their destination slot and group membership survive the detour.
use super::*;
use crate::game_world::movement_step::settling::GIVE_UP_AFTER_TICKS;

pub(super) const DETACH_AFTER: u16 = 120;
/// A stalled member this close to its slot has arrived beside it, as a single unit
/// does beside an occupied goal. A detour cannot do better.
const BESIDE_SLOT: i64 = 2 * 1024;
const ACCEPT_BESIDE_AFTER: u16 = 120;
/// A member that gave up far from its slot asks for a new route this often,
/// for as long as it stays there: a jam clears, and one route per stranded soldier
/// every interval is the whole cost.
const RETRY_EVERY: u64 = 256;
/// A member is judged for a detour on its own turn this often.
const DETACH_EVERY: u64 = 4;

impl GameWorld {
    /// Route and member state of a unit, for local march diagnosis.
    pub fn formation_member_status(&self, id: EntityId) -> String {
        let Some(unit) = self.lookup.get(&id).map(|&index| &self.units[index]) else {
            return String::new();
        };
        let group = unit
            .formation
            .and_then(|leader| self.formations.get(&leader));
        let member = group.and_then(|g| g.member_index(id).map(|at| &g.members[at]));
        format!(
            "active {} at {:?} since {} of {} planner {} order {:?} route {} obstruction {:?} member {:?}",
            self.active_movers.contains(id),
            unit.state.position,
            unit.planning_since,
            self.tick.0,
            unit.planner.is_some(),
            unit.order.map(|o| (o.waypoint, o.destination)),
            unit.route.len(),
            unit.obstruction
                .map(|o| (o.blocked, o.pass_until, o.last_tick, o.search_tick)),
            member.map(|m| (
                m.goal,
                m.target,
                m.arrived,
                m.detached,
                m.blocked,
                m.stalled,
                m.following_corridor
            )),
        )
    }

    /// Test probe: (group direct, carrier navigating, detached, blocked ticks).
    #[cfg(test)]
    pub(crate) fn formation_member_probe(&self, id: EntityId) -> Option<(bool, bool, bool, u16)> {
        let unit = &self.units[*self.lookup.get(&id)?];
        let leader = unit.formation?;
        let group = self.formations.get(&leader)?;
        let member = &group.members[group.member_index(id)?];
        let navigating = self.units[self.lookup[&leader]].order.is_some();
        Some((group.direct, navigating, member.detached, member.blocked))
    }

    /// Test probe: a member's slot offset and rank in its group, and the
    /// heading of the anchor path leg the group is on.
    #[cfg(test)]
    pub(crate) fn formation_slot_probe(
        &self,
        id: EntityId,
    ) -> Option<((WorldPosition, usize), WorldPosition)> {
        let leader = self.units[*self.lookup.get(&id)?].formation?;
        let group = self.formations.get(&leader)?;
        let member = &group.members[group.member_index(id)?];
        Some(((member.offset, member.rank), group.travel_heading))
    }

    pub(super) fn reset_group_detours(&mut self, group: &mut Group) {
        for member in group.members.iter_mut().filter(|member| member.detached) {
            let index = self.lookup[&member.id];
            self.clear_planner(index);
            self.units[index].order = None;
            self.units[index].route.clear();
            self.units[index].obstruction = None;
            self.set_movement_error(index, None);
            self.units[index].state.planning = false;
            self.active_movers.remove(member.id);
            member.detached = false;
        }
    }

    /// The group a blocked member keeps moving with on a deck or in a one-lane
    /// passage: friendly bodies pass there at the friendly hard distance, so a
    /// knot of them at the mouth or on the lane cannot lock it. This holds for
    /// any member still on its way: the anchor may be long gone, the lane's
    /// rear detached, and the knot made of several groups of the same army.
    pub(crate) fn single_file_group(&self, index: usize) -> Option<EntityId> {
        let unit = &self.units[index];
        let leader = unit.formation?;
        let group = self.formations.get(&leader)?;
        (group.members.len() > 1
            && group
                .member_index(unit.state.id)
                .is_some_and(|at| !group.members[at].arrived))
        .then_some(leader)
    }

    /// A grouped member's current steering target, uncounted: traffic
    /// queries read it without charging group work.
    pub(crate) fn formation_member_target(&self, index: usize) -> Option<WorldPosition> {
        let unit = &self.units[index];
        let group = self.formations.get(&unit.formation?)?;
        let member = &group.members[group.member_index(unit.state.id)?];
        (!member.detached).then_some(member.target)
    }

    pub(crate) fn is_detached_member(&self, index: usize) -> bool {
        let unit = &self.units[index];
        unit.formation
            .and_then(|leader| self.formations.get(&leader))
            .and_then(|group| {
                group
                    .member_index(unit.state.id)
                    .map(|at| group.members[at].detached)
            })
            .unwrap_or(false)
    }

    /// True when a member stopped short and may still try again.
    pub(super) fn retry_pending(&self, member: &Member) -> bool {
        member.stalled >= GIVE_UP_AFTER_TICKS
            && !member.arrived
            && path::squared(
                self.units[self.lookup[&member.id]].state.position,
                member.goal,
            ) > BESIDE_SLOT.pow(2)
    }

    fn beside_slot(&self, member: &Member) -> bool {
        let index = self.lookup[&member.id];
        path::squared(self.units[index].state.position, member.goal) <= BESIDE_SLOT.pow(2)
    }

    fn accept_arrivals_beside_slots(&mut self) {
        let mut accepted = Vec::new();
        for group in self.formations.active.values() {
            for (at, member) in group.members.iter().enumerate() {
                if !member.arrived
                    && !member.detached
                    && member.stalled >= ACCEPT_BESIDE_AFTER
                    && self.beside_slot(member)
                {
                    accepted.push((self.units[self.lookup[&member.id]].formation, at));
                }
            }
        }
        for (leader, at) in accepted {
            let Some(group) = leader.and_then(|leader| self.formations.get_mut(&leader)) else {
                continue;
            };
            let id = group.members[at].id;
            group.members[at].arrived = true;
            let index = self.lookup[&id];
            self.units[index].obstruction = None;
        }
    }

    pub(super) fn detach_blocked_members(&mut self) {
        self.accept_arrivals_beside_slots();
        let tick = self.tick.0;
        let ids = self
            .formations
            .active
            .values()
            .flat_map(|group| group.members.iter())
            .inspect(|_| self.group_work.members(1))
            .filter(|member| {
                if member.detached || member.arrived {
                    return false;
                }
                // Each member looks for a detour on its own turn, every fourth tick.
                if !(tick + u64::from(member.id.0)).is_multiple_of(self.config.ticks(DETACH_EVERY))
                {
                    return false;
                }
                if member.stalled >= GIVE_UP_AFTER_TICKS {
                    return self.retry_pending(member)
                        && (tick + u64::from(member.id.0))
                            .is_multiple_of(self.config.ticks(RETRY_EVERY));
                }
                if member.blocked >= DETACH_AFTER {
                    return true;
                }
                // Beside its slot a detour cannot do better, and a crowd would
                // send it round for ever: it stalls on to its arrival there.
                if member.stalled >= 60 {
                    return !self.beside_slot(member);
                }
                {
                    let index = self.lookup[&member.id];
                    let unit = &self.units[index];
                    unit.state.position == unit.state.previous_position
                        && unit.obstruction.is_some_and(|o| o.blocked >= 32)
                        && self.stationary_external_traffic(index)
                }
            })
            .map(|member| member.id)
            .collect::<Vec<_>>();
        for id in ids {
            self.detach_member(id);
        }
    }

    pub(super) fn detach_member(&mut self, id: EntityId) {
        let index = self.lookup[&id];
        let Some(leader) = self.units[index].formation else {
            return;
        };
        let group = &self.formations[&leader];
        let Some(at) = group.member_index(id) else {
            return;
        };
        let member = &group.members[at];
        let mut cursor = member.cursor;
        let goal = if self.units[self.lookup[&leader]].order.is_some() {
            group
                .path
                .point(
                    (member.progress + 8 * 1024).min(group.path.end()),
                    &mut cursor,
                )
                .0
        } else {
            member.goal
        };
        let replacement = group
            .members
            .iter()
            .find(|member| member.id != id && !member.detached)
            .map(|member| member.id);
        if let Some(group) = self.formations.get_mut(&leader) {
            let member = &mut group.members[at];
            member.blocked = 0;
        }
        if id == leader {
            let Some(replacement) = replacement else {
                return;
            };
            let Some(group) = self.formations.remove(&leader) else {
                return;
            };
            self.hand_over_route(leader, replacement);
            for member in &group.members {
                self.units[self.lookup[&member.id]].formation = Some(replacement);
            }
            self.formations.insert(replacement, group);
        }
        let origin = self.units[index].state.position;
        let fast_left = self.fast_route_allowance() > 0;
        let previous = self.take_planner(index);
        let previous_caller = self.units[index].route_caller;
        let Ok((waypoint, route, planner, planning, fast_tried)) =
            self.order_route(index, origin, goal, false, None)
        else {
            self.units[index].route_caller = previous_caller;
            self.store_planner(index, previous);
            return;
        };
        // A detour its fast attempt cannot settle and that gets no slot would
        // queue behind its player's two near searches: with no AI at all,
        // 8,288 such detours expired and stopped their members. It keeps
        // following its group instead and may detach again later.
        if planning && planner.is_none() {
            self.units[index].route_caller = previous_caller;
            self.store_planner(index, previous);
            let attribution = &mut self.route_metrics.attribution;
            attribution.detours_declined += 1;
            attribution.detours_without_fast += u64::from(!fast_left);
            if let Some(group) = self
                .formations
                .get_mut(&self.units[index].formation.unwrap_or(leader))
                && let Some(at) = group.member_index(id)
            {
                group.members[at].stalled = 0;
            }
            return;
        }
        self.install_formation_route(
            index, origin, goal, waypoint, route, planner, planning, fast_tried,
        );
        self.units[index].state.planning = planning;
        self.units[index].state.moving = !planning;
        self.units[index].state.task = UnitTask::Moving;
        // Recovery must retain the traffic wait already earned. Clearing it
        // here makes a member wait for friendly passing permission twice.
        if let Some(obstruction) = &mut self.units[index].obstruction {
            obstruction.goal = goal;
        }
        self.set_movement_error(index, None);
        let Some(group) = self.units[index]
            .formation
            .and_then(|leader| self.formations.get_mut(&leader))
        else {
            return;
        };
        let Some(at) = group.member_index(id) else {
            return;
        };
        group.members[at].detached = true;
        group.members[at].following_corridor = true;
        group.members[at].remaining = i64::MAX;
    }

    #[inline(never)] // a symbol of its own for the Callgrind stage counters
    pub(crate) fn rejoin_detached_members(&mut self) {
        // A detour body that gains no half tile along its own route while it
        // has an order and no search pending is not always counted by traffic
        // obstruction: one was seen rocking at a deck mouth for 5,000 ticks.
        // Count those ticks in `blocked`, unused by a detached member, against
        // its best distance in `remaining`; at the give-up it rejoins.
        let step = self.config.reference_ticks_per_tick();
        let mut still = Vec::new();
        let mut scanned = 0;
        for (&leader, group) in &self.formations.active {
            scanned += group.members.len();
            for (at, member) in group.members.iter().enumerate() {
                let index = self.lookup[&member.id];
                if member.detached
                    && !self.units[index].state.planning
                    && let Some(order) = self.units[index].order
                {
                    // Route left: whole tiles still queued plus the leg.
                    let left = self.units[index].route.len() as i64 * 1024
                        + path::distance(self.units[index].state.position, order.waypoint);
                    still.push((leader, at, left));
                }
            }
        }
        self.passes
            .record(crate::game_world::Pass::DetachedScan, scanned);
        for (leader, at, left) in still {
            if let Some(member) = self
                .formations
                .get_mut(&leader)
                .map(|group| &mut group.members[at])
            {
                if left + 512 <= member.remaining {
                    member.remaining = left;
                    member.blocked = 0;
                } else {
                    member.blocked = member.blocked.saturating_add(step);
                }
            }
        }
        let mut ready = Vec::new();
        for (&leader, group) in &self.formations.active {
            let navigating = self.units[self.lookup[&leader]].order.is_some();
            for member in group
                .members
                .iter()
                .inspect(|_| self.group_work.members(1))
                .filter(|member| member.detached)
            {
                self.group_work.members(1);
                let index = self.lookup[&member.id];
                let unit = self.units[index].state;
                // A traffic wait is not an unreachable verdict. In particular,
                // successful completion of an intermediate checkpoint must
                // rejoin the corridor even after the carrier has arrived.
                let timed_out = !navigating && self.units[index].last_movement_error.is_some();
                // A detached body wedged in traffic ends its detour too: back
                // on the corridor it may detach again along a new route.
                let wedged = self.units[index]
                    .obstruction
                    .is_some_and(|o| o.blocked >= GIVE_UP_AFTER_TICKS)
                    || member.blocked >= GIVE_UP_AFTER_TICKS
                    // A search from a deck's diagonal edge rarely answers. The
                    // deck has one way on: stop asking and take the corridor.
                    || (unit.planning
                        && self.tick.0.saturating_sub(self.units[index].planning_since)
                            >= self.config.ticks(u64::from(GIVE_UP_AFTER_TICKS))
                        && self.near_deck(unit.position));
                let near = self.units[index].order.is_some_and(|order| {
                    navigating && path::squared(unit.position, order.destination) <= 512_i64.pow(2)
                }) || (!navigating
                    && path::squared(unit.position, member.goal) <= 512_i64.pow(2)
                    && self.clear_edge(index, unit.position, member.goal, false));
                let ended = self.units[index].order.is_none() && !unit.planning;
                if unit.position == member.goal || near || ended || timed_out || wedged {
                    ready.push((member.id, timed_out || (wedged && !navigating)));
                }
            }
        }
        for (id, timed_out) in ready {
            self.combat.quiet.wake(id);
            self.combat.healing.wake(id);
            let index = self.lookup[&id];
            self.clear_planner(index);
            self.units[index].order = None;
            self.units[index].route.clear();
            self.units[index].obstruction = None;
            self.set_movement_error(index, None);
            self.units[index].state.planning = false;
            self.active_movers.remove(id);
            let Some(group) = self.units[index]
                .formation
                .and_then(|leader| self.formations.get_mut(&leader))
            else {
                continue;
            };
            let Some(at) = group.member_index(id) else {
                continue;
            };
            let member = &mut group.members[at];
            member.detached = false;
            member.blocked = 0;
            member.remaining = i64::MAX;
            member.stalled = if timed_out { GIVE_UP_AFTER_TICKS } else { 0 };
            member.arrived = self.units[index].state.position == member.goal;
            self.units[index].state.moving = !member.arrived && !timed_out;
            self.units[index].state.task = if self.units[index].state.moving {
                UnitTask::Moving
            } else {
                UnitTask::Idle
            };
        }
    }
}

impl GameWorld {
    pub(in crate::game_world) fn quality_member_obstructed(&self, id: EntityId) -> bool {
        let Some(unit) = self.lookup.get(&id).map(|&i| &self.units[i]) else {
            return false;
        };
        unit.formation
            .and_then(|g| self.formations.get(&g))
            .and_then(|g| g.member_index(id).map(|i| &g.members[i]))
            .is_some_and(|m| m.blocked > 0)
    }
}
