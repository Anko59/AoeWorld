use super::*;
use crate::game_path::segment_length;

mod busy;
mod regiment;

impl GameWorld {
    /// One route, one scheduler slot and one bounded waypoint FIFO per army.
    #[track_caller]
    pub fn issue_formation_move(
        &mut self,
        player: PlayerId,
        ids: &[EntityId],
        form: Formation,
        destination: WorldPosition,
        queued: bool,
        attack_move: bool,
    ) -> Result<(), EconomyError> {
        self.issue_formation_move_prepared(
            player,
            ids,
            form,
            destination,
            queued,
            attack_move,
            None,
        )
    }

    /// `issue_formation_move` with the read-only half already decided on a
    /// worker.
    #[track_caller]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn issue_formation_move_prepared(
        &mut self,
        player: PlayerId,
        ids: &[EntityId],
        form: Formation,
        destination: WorldPosition,
        queued: bool,
        attack_move: bool,
        prepared: Option<PreparedFormationMove>,
    ) -> Result<(), EconomyError> {
        // Every refusal counts: members, destination and the route's issue.
        self.formation_move(
            player,
            ids,
            form,
            destination,
            queued,
            attack_move,
            prepared,
        )
        .inspect_err(|_| self.route_metrics.attribution.group_orders_rejected += 1)
    }

    #[track_caller]
    #[allow(clippy::too_many_arguments)]
    fn formation_move(
        &mut self,
        player: PlayerId,
        ids: &[EntityId],
        form: Formation,
        destination: WorldPosition,
        queued: bool,
        attack_move: bool,
        prepared: Option<PreparedFormationMove>,
    ) -> Result<(), EconomyError> {
        let (selection, mut leg) = match prepared {
            Some(prepared) => (prepared.selection, prepared.leg),
            None => (
                self.plan_formation_move(player, ids, destination, attack_move),
                None,
            ),
        };
        let Prepared {
            named,
            mut ids,
            mut centroid,
            destination,
        } = selection?;
        self.route_metrics.attribution.group_members_left_out += (named - ids.len()) as u64;
        let destination = destination?;
        for &id in &ids {
            self.demand_attempt(id, destination);
        }
        if !queued && self.army_objective(player, destination) {
            let count = ids.len();
            ids.retain(|&id| !self.on_objective(id, form, attack_move, destination));
            if ids.len() != count {
                self.formations.columns[11] += (count - ids.len()) as u64;
                if ids.is_empty() {
                    return Ok(());
                }
                self.formations.columns[12] += ids.len() as u64;
                centroid = self.formation_members(player, &ids)?.1;
                leg = None;
            }
        }
        let leader = ids[0];
        let existing = self.units[self.lookup[&leader]].formation.unwrap_or(leader);
        if !queued
            && self.formations.get(&existing).is_some_and(|group| {
                !group.settled
                    && group.form == form
                    && group.attack_move == attack_move
                    // Combat firing points are contacts: a nearby one may enter range.
                    && if attack_move {
                        group.marker.position == destination
                    } else {
                        near_goal(group.destination, destination)
                    }
                    && group.members.iter().map(|m| m.id).eq(ids.iter().copied())
            })
        {
            return Ok(());
        }
        let member_pending = if queued {
            ids.iter()
                .filter_map(|id| self.move_queues.get(id))
                .map(|queue| queue.pending.len())
                .max()
                .unwrap_or(0)
        } else {
            0
        };
        if queued
            && member_pending > 0
            && let Some(group) = self.formations.get(&existing)
            && group.members.iter().map(|m| m.id).eq(ids.iter().copied())
            && !group.settled
        {
            // A group leg would run before a member's earlier scalar legs:
            // append to the scalar FIFOs, which keep each leg's attack-move.
            let pending = group.queue.len();
            let width = Self::move_queue_width();
            if ids.iter().any(|id| {
                self.move_queues
                    .get(id)
                    .map_or(0, |queue| queue.pending.len())
                    + 1
                    + pending
                    >= width
            }) {
                return Err(EconomyError::OrderTooLarge);
            }
            let marker = self.shared_waypoint(destination, attack_move);
            for &id in &ids {
                self.move_queues
                    .entry(id)
                    .or_default()
                    .pending
                    .push_back(marker);
                self.vassal_player_override(id);
            }
            self.wake_parked_formation(existing);
            return Ok(());
        }
        if queued
            && let Some(group) = self.formations.get(&existing)
            && group.members.iter().map(|m| m.id).eq(ids.iter().copied())
            && !group.settled
        {
            if group.queue.len() + 1 + member_pending >= MAX_MOVE_DESTINATIONS {
                return Err(EconomyError::OrderTooLarge);
            }
            let marker = self.shared_waypoint(destination, attack_move);
            let group = self
                .formations
                .get_mut(&existing)
                .ok_or(EconomyError::UnknownEntity)?;
            group.queue.push_back(marker);
            group.direct = false;
            for &id in &ids {
                self.vassal_player_override(id);
            }
            self.wake_parked_formation(existing);
            return Ok(());
        }
        if queued && self.queue_behind_busy_members(&mut ids, destination, attack_move)? {
            if ids.is_empty() {
                return Ok(());
            }
            centroid = self.formation_members(player, &ids)?.1;
            leg = None;
        }
        let leader = ids[0];
        let laid_out = leg.is_some();
        let leg = match leg {
            Some(leg) => leg?,
            None => {
                self.plan_formation_leg(player, &ids, centroid, destination, form, attack_move)?
            }
        };
        let Leg {
            origin,
            requested_destination,
            destination,
            breach,
            mut group,
        } = leg;
        let index = self.lookup[&leader];
        let previous = self.take_planner(index);
        let previous_caller = self.units[index].route_caller;
        self.route_metrics.attribution.group_orders += 1;
        // A column discards tactical planning on entry. Give it a pending
        // origin instead. If anything forces a tactical turn, the regular
        // fair service will see a waiting request in that same tick.
        let planned = if self.strategic_leg(player, origin, requested_destination)
            && breach.is_none()
            && self.has_route_navigation()
            && self.saved_route_for(leader, true).is_none()
        {
            self.route_metrics.strategic_legs += 1;
            self.route_metrics.deferred_musters += u64::from(self.formations.assembling);
            self.units[index].route_renewals = 0;
            self.units[index].route_caller = Some(std::panic::Location::caller());
            Ok((origin, VecDeque::new(), None, true, false))
        } else {
            self.order_route(index, origin, destination, breach.is_some(), None)
        };
        let (waypoint, route, planner, planning, fast_tried) = match planned {
            Ok(plan) => plan,
            Err(error) => {
                self.units[index].route_caller = previous_caller;
                self.store_planner(index, previous);
                return Err(error.into());
            }
        };
        let (waypoint, route) = if self.has_route_navigation() {
            (waypoint, route)
        } else {
            (destination, VecDeque::new())
        };
        self.route_metrics.attribution.group_stopped_short +=
            u64::from(destination != requested_destination);
        for &id in &ids {
            self.demand_accepted(id);
        }
        let caller = self.units[index].route_caller;
        self.units[index].route_caller = previous_caller;
        self.invalidate_route_planner(index);
        self.leave_groups(&ids);
        self.units[index].route_caller = caller;
        for &id in &ids {
            let i = self.lookup[&id];
            self.stop_movement(i);
            self.pack_for_move(i);
            if self.units[i].state.kind == UnitKind::Monk {
                self.cancel_relic_order(id);
            }
            self.stop_gathering(id);
            self.cancel_attack(id);
            self.cancel_auto_scout(id);
            self.discard_move_queue_for_order(id);
            self.economy.builders.remove(&id);
            self.units[i].formation = Some(leader);
            self.units[i].state.task = UnitTask::Moving;
            self.units[i].state.moving = true;
            self.set_movement_error(i, None);
            self.active_movers.remove(id);
            self.refresh_spacing_order(id);
        }
        // A unit packed for the march moves at its marching speed.
        group.speed = self.group_speed(&group).0;
        group.pace = group.speed;
        group.marker = self.shared_waypoint(
            if breach.is_some() {
                requested_destination
            } else {
                destination
            },
            attack_move,
        );
        group.path = path::Path::new(
            std::iter::once(origin)
                .chain(std::iter::once(waypoint))
                .chain(route.iter().copied()),
            self.group_work.clone(),
        );
        if !laid_out {
            self.layout_formation_leg(&ids, &mut group);
        }
        self.project_members(&mut group);
        self.formations.insert(leader, group);
        self.install_formation_route(
            index,
            origin,
            destination,
            waypoint,
            route,
            planner,
            planning,
            fast_tried,
        );
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn install_formation_route(
        &mut self,
        index: usize,
        origin: WorldPosition,
        destination: WorldPosition,
        waypoint: WorldPosition,
        route: VecDeque<WorldPosition>,
        planner: Option<RoutePlanner>,
        planning: bool,
        fast_tried: bool,
    ) {
        let dx = i64::from(waypoint.x) - i64::from(origin.x);
        let dy = i64::from(waypoint.y) - i64::from(origin.y);
        self.discard_route_lookahead(index);
        self.units[index].route_issuer = self.current_route_issuer();
        self.units[index].route_work_kind = self.current_route_work_kind();
        self.units[index].order = Some(MovementOrder {
            origin,
            destination,
            waypoint,
            target_tile: destination.tile_floor(),
            segment_length: segment_length(dx, dy),
            travelled: 0,
            speed_carry: 0,
        });
        self.units[index].route = route;
        self.units[index].state.planning = planning;
        self.units[index].planning_since = self.tick.0;
        self.units[index].fast_route_tried = fast_tried;
        self.store_planner(index, planner);
        let id = self.units[index].state.id;
        self.active_movers.insert(id);
    }

    /// Members of the same kind and player share their physical cap for
    /// this scan. Keep the road bonus and the formation limit per body.
    pub(super) fn member_speeds(&self) -> impl FnMut(UnitKind, PlayerId) -> (u64, u64) + '_ {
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

    pub(super) fn group_speed(&self, group: &Group) -> ((u64, u64), bool) {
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

    /// The carrier of `leader`'s group proved `target` unreachable. Rather
    /// than leave every member steering at its slot across the water, the
    /// group's next leg goes to `nearest` (the reachable tile nearest the
    /// destination that the search proved; the anchor when it proved none),
    /// where the group forms. False when a queued waypoint follows, or the
    /// failed leg already aimed there (so it cannot repeat).
    pub(crate) fn stop_group_short(
        &mut self,
        leader: EntityId,
        target: TileCoord,
        nearest: Option<TileCoord>,
    ) -> bool {
        let Some(group) = self.formations.get_mut(&leader) else {
            return false;
        };
        let stop = nearest.unwrap_or_else(|| group.anchor.tile_floor());
        if !group.queue.is_empty() || stop == target {
            return false;
        }
        let Ok(stop) = WorldPosition::from_tile_center(stop) else {
            return false;
        };
        group.queue.push_front(MovementWaypoint {
            position: stop,
            attack_move: group.attack_move,
            ..group.marker
        });
        true
    }

    pub(super) fn next_formation_order(&mut self, leader: EntityId, group: &mut Group) {
        let index = self.lookup[&leader];
        let player = self.units[index].state.player;
        let breached = group.breach.take().map(|_| group.marker);
        let mut continuation = breached;
        while let Some(marker) = continuation.take().or_else(|| group.queue.pop_front()) {
            let (destination, attack_move) = marker.leg();
            let ids: Vec<_> = group.members.iter().map(|member| member.id).collect();
            let requested_destination = destination;
            let Ok((destination, breach)) = self.formation_leg(
                player,
                group.anchor,
                destination,
                group.form,
                &ids,
                attack_move,
            ) else {
                continue;
            };
            if let Ok((waypoint, route, planner, planning, fast_tried)) =
                self.order_route(index, group.anchor, destination, breach.is_some(), None)
            {
                self.route_metrics.attribution.group_stopped_short +=
                    u64::from(destination != requested_destination);
                let (waypoint, route) = if self.has_route_navigation() {
                    (waypoint, route)
                } else {
                    (destination, VecDeque::new())
                };
                group.destination = destination;
                group.marker = marker;
                group.attack_move = attack_move;
                group.continuing_after_building =
                    attack_move && (group.continuing_after_building || Some(marker) == breached);
                group.breach = breach;
                group.heading = WorldPosition::new(
                    destination.x - group.anchor.x,
                    destination.y - group.anchor.y,
                );
                if group.heading == WorldPosition::new(0, 0) {
                    group.heading = group.travel_heading;
                }
                group.travel_heading = group.heading;
                group.facing = facing_for(
                    i64::from(group.heading.x),
                    i64::from(group.heading.y),
                    group.facing,
                );
                // Rear members still need the bends behind this waypoint.
                // Extend the common distance frame instead of extrapolating
                // a new first edge backwards through the old wall or river.
                let cursors: Vec<_> = group.members.iter().map(|m| (m.cursor, m.carry)).collect();
                self.group_work.members(group.members.len() as u64);
                group.path.continue_from(
                    group.progress,
                    group.anchor,
                    std::iter::once(waypoint).chain(route.iter().copied()),
                );
                group.path_cursor = group.path.cursor_at(group.progress);
                group.taut_end = None;
                self.reset_group_detours(group);
                self.assign_group_slots(group);
                for (member, (cursor, carry)) in group.members.iter_mut().zip(cursors) {
                    self.group_work.members(1);
                    member.cursor = cursor;
                    let position = self.units[self.lookup[&member.id]].state.position;
                    member.progress = group.path.relocate(position, &mut member.cursor);
                    member.detour_progress = member.progress;
                    member.carry = carry;
                    member.following_corridor = true;
                }
                group.direct =
                    group.queue.is_empty() && self.direct_order(group.anchor, destination, group);
                group.settled = false;
                self.install_formation_route(
                    index,
                    group.anchor,
                    destination,
                    waypoint,
                    route,
                    planner,
                    planning,
                    fast_tried,
                );
                return;
            }
        }
    }
}
