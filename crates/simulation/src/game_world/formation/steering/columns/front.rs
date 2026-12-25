use super::*;

impl GameWorld {
    pub(super) fn finish_column(&mut self, leader: EntityId, index: usize) {
        self.clear_planner(index);
        self.discard_route_lookahead(index);
        self.units[index].order = None;
        self.units[index].route.clear();
        self.units[index].state.planning = false;
        self.active_movers.remove(leader);
        self.agenda
            .cancel(crate::game_world::agenda::Phase::Mover, leader);
        if let Some(mut group) = self.formations.remove(&leader) {
            group.anchor = group.destination;
            group.progress = group.path.end();
            group.column_since = None;
            debug_assert!(group.queue.is_empty());
            group.settled = true;
            self.formations.columns[3] += group.members.len() as u64;
            self.formations.insert(leader, group);
        }
    }

    pub(super) fn release_column(&mut self, leader: EntityId, index: usize) {
        let Some(g) = self.formations.active.get_mut(&leader) else {
            return;
        };
        g.column_since = None;
        g.column_from = self.tick.0 + self.config.ticks(80);
        // Give local navigation the lead. A return to strategic travel
        // requires both progress and the actual remaining detour.
        g.tactical_leg = true;
        self.formations.columns[4] += 1;
        if self.units[index].order.is_some() {
            // The unconsumed strategic corridor starts at the last
            // strategic anchor. Tactical route service will rebuild it.
            self.units[index].route.clear();
            let needs_route = self.has_route_navigation();
            if !needs_route && let Some(order) = &mut self.units[index].order {
                order.waypoint = order.destination;
                order.segment_length = path::distance(order.origin, order.destination) as u32;
            }
            self.units[index].state.planning = needs_route;
            self.units[index].planning_since = self.tick.0;
            self.units[index].fast_route_tried = false;
            self.active_movers.insert(leader);
        }
    }

    /// Move the shared anchor once for the elapsed time. Each member walks
    /// toward its translated slot through clear ground. A blocked front or a
    /// column with no moving members requests a normal tactical route.
    pub(super) fn column_step(
        &self,
        g: &Group,
        index: usize,
        reach: i64,
        elapsed: u64,
        step: &mut ColumnStep,
    ) -> Option<WorldPosition> {
        if reach == 0 {
            return None;
        }
        let at = self.column_front(index, g, reach, step)?;
        if at == g.anchor || self.watched_tile(at.tile_floor()) {
            return None;
        }
        step.moves = self.column_landings(g, at, elapsed, step.walked)?;
        Some(at)
    }

    /// How far a man of a column has marched since its last turn, which his
    /// position does not show yet.
    pub(crate) fn unpaid_stride(&self, id: EntityId) -> Option<(i64, i64)> {
        let &index = self.lookup.get(&id)?;
        let leader = self.units[index].formation?;
        let g = self.formations.get(&leader)?;
        let elapsed = self.tick.0.saturating_sub(g.column_since?);
        if g.members[g.member_index(id)?].detached {
            return None;
        }
        let &carrier = self.lookup.get(&leader)?;
        let next = self.units[carrier].route.front().copied();
        let next = next.unwrap_or(g.destination);
        let (num, den) = g.speed;
        let reach = u128::from(elapsed) * u128::from(num) / u128::from(den.max(1));
        let to = path::step(g.anchor, next, i32::try_from(reach).unwrap_or(i32::MAX));
        let stride = (i64::from(to.x - g.anchor.x), i64::from(to.y - g.anchor.y));
        (stride != (0, 0)).then_some(stride)
    }

    /// Steer the entire company along one leg. Reuse its FIFO until the
    /// direction changes, the leg ends or new ground blocks the next step.
    /// This route is private to the dormant carrier. Only the ordinary
    /// scheduler may own its planner once the group wakes for combat.
    fn column_front(
        &self,
        index: usize,
        g: &Group,
        reach: i64,
        step: &mut ColumnStep,
    ) -> Option<WorldPosition> {
        let from = g.anchor;
        let goal = g.destination;
        let u = self.units[index].state;
        let mut at = from;
        let mut left = reach;
        let route = &mut step.route;
        route.clone_from(&self.units[index].route);
        step.reused = !route.is_empty();
        let roads = !self.economy.roads.is_empty();
        loop {
            if route.is_empty() {
                let direct = path::step(at, goal, left as i32);
                if !step.planned
                    && !g.follow_corridor
                    && !self.roads_near(at.tile_floor(), goal.tile_floor())
                    && self.ride_segment_clear(u.kind, at, direct)
                    && self.building_step_clear(at.tile_floor(), direct.tile_floor())
                {
                    // No road is near: the way costs its own length.
                    let last = path::distance(at, direct);
                    step.walked.0 += last;
                    step.walked.1 += last;
                    return Some(direct);
                }
                // Keep the pieces of the same road until it brings the
                // column closer. Starting over halfway round a wall would
                // lead the army back to the wall on every turn.
                let mut planner = crate::game_world::route_scheduler::leg_planner(
                    at.tile_floor(),
                    goal.tile_floor(),
                );
                if g.whole_road {
                    planner.whole_road();
                } else {
                    planner.scout_first_leg();
                }
                step.planned = true;
                let start = path::distance(at, goal);
                // A paid leg can span more than one emitted segment.
                // Drain the rest before dropping this private planner.
                // Once closer, never start another search on this turn.
                let mut closer = false;
                while !closer || planner.has_route_continuation() {
                    let budget = if closer {
                        0
                    } else {
                        self.fast_route_allowance().saturating_sub(step.walk_work)
                    };
                    let leg = self.poll_world_route_planner(
                        &mut planner,
                        budget,
                        &|| false,
                        u.kind,
                        u.player,
                    );
                    step.limited = planner.scout_limited();
                    step.work = planner.work();
                    step.walk_work = step.work.saturating_sub(planner.road_work());
                    let aoe_map::RoutePlannerPoll::Path(path) = leg else {
                        if !route.is_empty() {
                            break;
                        }
                        // A proof from the new component cannot stop a
                        // column on the old side of a crossing.
                        if at != from {
                            return Some(at);
                        }
                        if matches!(leg, aoe_map::RoutePlannerPoll::Unreachable) && !step.limited {
                            step.sealed = Some(planner.nearest_reachable());
                        }
                        return None;
                    };
                    route.extend(
                        path.tiles
                            .into_iter()
                            .skip(1)
                            .filter_map(|t| WorldPosition::from_tile_center(t).ok()),
                    );
                    closer |= route
                        .back()
                        .is_some_and(|&end| path::distance(end, goal) < start);
                }
            }
            let mut blocked = false;
            while left > 0
                && let Some(&next) = route.front()
            {
                // One tile at a time, each at the pace of its own ground.
                let on = roads && self.on_road(u.kind, at);
                let far = if on {
                    road_reach(left as u64) as i64
                } else {
                    left
                };
                let far = if roads { far.min(1024) } else { far };
                let to = path::step(at, next, far as i32);
                if !self.ride_segment_clear(u.kind, at, to)
                    || !self.building_step_clear(at.tile_floor(), to.tile_floor())
                {
                    blocked = true;
                    break;
                }
                let walked = path::distance(at, to);
                let paid = if on {
                    // Never free: a last crumb of reach would go on for ever.
                    (road_cost(walked as u64) as i64).max(walked.min(1))
                } else {
                    walked
                };
                step.walked.0 += walked;
                step.walked.1 += paid;
                left -= paid;
                if to == at && to != next {
                    break;
                }
                at = to;
                if to != next {
                    if roads {
                        continue;
                    }
                    break;
                }
                route.pop_front();
            }
            if !blocked {
                // A stored leg often ends just inside a component.
                // Keep walking from its entrance on this turn, with the
                // unused distance only. Never pay for a second planner.
                if route.is_empty()
                    && left > 1
                    && at != from
                    && at != goal
                    && !step.planned
                    && !self.watched_tile(at.tile_floor())
                {
                    continue;
                }
                break;
            }
            if at != from {
                // Walk what is open; the rest is planned from there.
                route.clear();
                break;
            }
            if step.planned {
                return None;
            }
            // Something was built on the way: plan again from here.
            route.clear();
            step.reused = false;
        }
        Some(at)
    }
}
