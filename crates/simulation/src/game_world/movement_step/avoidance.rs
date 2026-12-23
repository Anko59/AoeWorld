//! Short-range unit obstruction complements the shared static route planner.
//! Fine collision cells bound every probe; full refinements share a tick budget.
use crate::{GameWorld, MovementOrder, UnitTask};
use aoe_core::WorldPosition;

mod sidestep;
mod waiting;
pub(crate) use waiting::{Blocked, MoverTurn};

fn delta(a: WorldPosition, b: WorldPosition) -> (i64, i64) {
    (
        i64::from(a.x) - i64::from(b.x),
        i64::from(a.y) - i64::from(b.y),
    )
}

impl GameWorld {
    pub(crate) fn local_retry(&self, id: aoe_core::EntityId) -> bool {
        self.tick
            .0
            .wrapping_add(u64::from(id.0))
            .is_multiple_of(self.config.ticks(8))
    }

    pub(crate) fn refine_occupied_step(
        &mut self,
        index: usize,
        order: &mut MovementOrder,
        proposed: WorldPosition,
        step: u32,
    ) -> (WorldPosition, bool) {
        let unit = self.units[index].state;
        let plan = self.planned_sidestep(index, proposed);
        let refused = match &plan {
            Some(plan) => self.step_still_refused(index, plan),
            None => !self.local_unit_step_clear(index, unit.position, proposed),
        };
        if !refused {
            return (proposed, false);
        }
        let plan = plan.filter(|plan| !plan.opens());
        // A foundation can invalidate the next static waypoint while the body
        // still lies in the preceding tile. Return that route to the fair
        // scheduler instead of mistaking the new wall for temporary traffic.
        if self.local_retry(unit.id)
            && (self
                .economy
                .blocked_tiles
                .contains(&order.waypoint.tile_floor())
                || !self
                    .unit_tile_passable(unit.kind, order.waypoint.tile_floor(), &|| false)
                    .unwrap_or(false))
        {
            self.clear_planner(index);
            self.units[index].route.clear();
            self.units[index].fast_route_tried = false;
            self.units[index].planning_since = self.tick.0;
            order.origin = unit.position;
            order.waypoint = unit.position;
            order.travelled = 0;
            order.segment_length = 0;
            return (unit.position, true);
        }
        let turns = self.obstruction_turns(index);
        let searched_by = self.detour_rules(index);
        self.record_unit_obstruction(index);
        if let Some(plan) = &plan {
            self.remember_blocker(index, plan);
        }
        // The worker looked with the count before this tick: look again.
        let plan = plan.filter(|_| !turns);
        if self.detour_rules(index) != searched_by {
            self.mover_turn.blocked = None;
        }
        let retry = self.take_local_retry(index);
        if retry
            && self.units[index]
                .obstruction
                .is_some_and(|o| o.blocked >= 8)
            && (self.units[index]
                .obstruction
                .is_some_and(|o| o.blocked >= 48)
                && self.refine_free_arrival(index, order)
                || self.refine_unit_route(index, order)
                || self.refine_free_arrival(index, order))
        {
            // Spend this tick's earned distance on the refined segment;
            // searching must not repeatedly turn a moving worker into a wait.
            order.travelled = step.min(order.segment_length);
            let mut position = super::interpolate(*order, order.travelled);
            if !self.local_unit_step_clear(index, unit.position, position) {
                position = if self.units[index].obstruction.is_some() {
                    self.avoid_unit_step(index, position)
                } else {
                    unit.position
                };
                order.origin = position;
                let (dx, dy) = delta(order.waypoint, position);
                order.segment_length = crate::game_path::segment_length(dx, dy);
                order.travelled = 0;
            }
            let (dx, dy) = delta(position, unit.position);
            self.units[index].state.facing = super::facing_for(dx, dy, unit.facing);
            return (position, false);
        }
        let (dx, dy) = delta(order.waypoint, unit.position);
        if order.waypoint != order.destination
            && dx * dx + dy * dy <= 1536 * 1536
            && self.local_position_occupied(index, order.waypoint)
            && self.skip_keeps_deck_route(index, order.waypoint)
        {
            // Refine past an occupied intermediate tile, retaining the static
            // route's next waypoint and certified planner continuation.
            return (unit.position, true);
        }
        // Work approaches and overlapping spawns need continuous small steps
        // to fan out. Their blocked-tick budget still bounds these attempts;
        // separated ordinary traffic gets one sidestep per retry. A long
        // block backs off between sidestep rounds and waits in place.
        let position = if !self.sidestep_due(index) {
            unit.position
        } else if let Some(plan) = plan {
            self.step_aside(index, &plan)
        } else if turns {
            self.avoid_unit_step(index, proposed)
        } else {
            // The straight step was refused above.
            self.sidestep_now(index, proposed)
        };
        order.origin = position;
        let (dx, dy) = delta(order.waypoint, position);
        order.segment_length = crate::game_path::segment_length(dx, dy);
        order.travelled = 0;
        let (dx, dy) = delta(position, unit.position);
        self.units[index].state.facing = super::facing_for(dx, dy, unit.facing);
        (position, false)
    }

    /// Around a deck the waypoints are its only way on: the step past an occupied
    /// one must be an edge of the route's tile graph. Skipping a deck's mouth from
    /// beside it leaves a straight step off the deck's side, refused for ever.
    fn skip_keeps_deck_route(&self, index: usize, waypoint: WorldPosition) -> bool {
        let unit = self.units[index].state;
        let Some(&next) = self.units[index].route.front() else {
            return true;
        };
        let on_deck = [unit.position, waypoint, next].map(|at| self.near_deck(at));
        // Off the deck altogether, or along it: the straight step stays on the way.
        if on_deck == [false; 3] || on_deck == [true; 3] {
            return true;
        }
        let (from, to) = (unit.position.tile_floor(), next.tile_floor());
        from.x.abs_diff(to.x).max(from.y.abs_diff(to.y)) <= 1
            && self.unit_step_clear(unit.kind, from, to).unwrap_or(false)
    }

    /// The nearest walkable tile centre, in its own tile or the eight around it
    /// (a body pressed over a water corner beside a deck has none of its own),
    /// with a clear step from `from`. Runs only on a refused step.
    pub(crate) fn route_graph_centre(
        &self,
        index: usize,
        from: WorldPosition,
    ) -> Option<WorldPosition> {
        let kind = self.units[index].state.kind;
        let here = from.tile_floor();
        let mut best = None;
        for y in -1..=1 {
            for x in -1..=1 {
                let tile = aoe_core::TileCoord::new(here.x + x, here.y + y);
                let Ok(centre) = WorldPosition::from_tile_center(tile) else {
                    continue;
                };
                let (dx, dy) = (
                    i64::from(centre.x) - i64::from(from.x),
                    i64::from(centre.y) - i64::from(from.y),
                );
                let key = (dx * dx + dy * dy, tile.y, tile.x);
                if centre != from
                    && best.is_none_or(|(other, _)| key < other)
                    && self
                        .unit_tile_passable(kind, tile, &|| false)
                        .unwrap_or(false)
                    && self
                        .unit_position_step_clear(kind, from, centre)
                        .unwrap_or(false)
                {
                    best = Some((key, centre));
                }
            }
        }
        best.map(|(_, centre)| centre)
    }

    pub(crate) fn local_position_occupied(&self, index: usize, at: WorldPosition) -> bool {
        self.position_occupied(index, at, false)
    }

    pub(in crate::game_world) fn position_occupied(
        &self,
        index: usize,
        at: WorldPosition,
        stationary_only: bool,
    ) -> bool {
        let _span = self.fine_span("avoidance_query");
        self.collision_occupied(index, at, stationary_only)
    }

    pub(in crate::game_world) fn clear_edge(
        &self,
        index: usize,
        from: WorldPosition,
        to: WorldPosition,
        stationary_only: bool,
    ) -> bool {
        let (dx, dy) = delta(to, from);
        let parts = crate::game_path::segment_length(dx, dy).div_ceil(512) as i64;
        let mut previous = from;
        for n in 1..=parts {
            let next = WorldPosition::new(
                from.x + (dx * n / parts) as i32,
                from.y + (dy * n / parts) as i32,
            );
            if !self.clearance(index, previous, next, stationary_only) {
                return false;
            }
            previous = next;
        }
        true
    }

    /// Swept circles, including crossing traffic and stationary workers.
    /// The mover radius plus the maximum neighbour radius and half-step cover
    /// the whole segment. Existing overlaps may move apart, never tunnel.
    pub(crate) fn local_unit_step_clear(
        &self,
        index: usize,
        from: WorldPosition,
        to: WorldPosition,
    ) -> bool {
        self.clearance(index, from, to, false)
    }

    fn clearance(
        &self,
        index: usize,
        from: WorldPosition,
        to: WorldPosition,
        stationary_only: bool,
    ) -> bool {
        if from == to {
            return true;
        }
        let _span = self.fine_span("avoidance_query");
        // Crowded candidates need no terrain query once their sweep fails.
        self.collision_sweep(index, from, to, stationary_only, false)
            && self.body_step_clear(self.units[index].state.kind, from, to)
    }

    pub(in crate::game_world) fn collision_sweep_neighborhood(
        &self,
        index: usize,
        from: WorldPosition,
        to: WorldPosition,
        repairing_spawn: bool,
        neighbors: &super::collision::Neighborhood<'_>,
    ) -> bool {
        let _span = self.fine_span("body_sweep");
        let clear = self.collision_sweep_impl::<true>(
            index,
            from,
            to,
            false,
            repairing_spawn,
            super::collision::SweepContext {
                neighbors: Some(neighbors),
                ..Default::default()
            },
        );
        #[cfg(test)]
        crate::game_world::route_scheduler::GroupWork::unmeasured(|| {
            assert_eq!(
                clear,
                self.collision_sweep_full(index, from, to, false, repairing_spawn, None)
            );
        });
        clear
    }

    fn neighborhood_step_clear(
        &self,
        index: usize,
        from: WorldPosition,
        to: WorldPosition,
        neighbors: &super::collision::Neighborhood<'_>,
    ) -> bool {
        if from == to {
            return true;
        }
        let _span = self.fine_span("avoidance_query");
        self.collision_sweep_neighborhood(index, from, to, false, neighbors)
            && self.body_step_clear(self.units[index].state.kind, from, to)
    }

    pub(crate) fn arrival_slot_occupied(&self, index: usize) -> bool {
        self.local_retry(self.units[index].state.id)
            && self.can_adjust_arrival(index)
            && self.units[index].order.is_some_and(|order| {
                let (dx, dy) = delta(self.units[index].state.position, order.destination);
                dx.abs().max(dy.abs()) <= 8 * 1024
                    && self
                        .destination_point_reserved(order.destination, self.units[index].state.id)
            })
    }

    pub(super) fn can_adjust_arrival(&self, index: usize) -> bool {
        let unit = self.units[index].state;
        if unit.task != UnitTask::Moving
            || self.economy.gatherers.contains_key(&unit.id)
            || self.economy.builders.contains_key(&unit.id)
            || self.economy.garrison_orders.contains_key(&unit.id)
            || self.combat.attackers.contains_key(&unit.id)
            || self.hunting_target(unit.id).is_some()
        {
            return false;
        }
        true
    }

    fn refine_free_arrival(&mut self, index: usize, order: &mut MovementOrder) -> bool {
        let unit = self.units[index].state;
        let (x, y) = delta(unit.position, order.destination);
        if !self.can_adjust_arrival(index)
            || x.abs().max(y.abs()) > 2 * 1024
            || (self.units[index].obstruction.is_none_or(|o| o.blocked < 48)
                && !self.destination_point_reserved(order.destination, unit.id)
                && !self.position_occupied(index, order.destination, true))
        {
            return false;
        }
        let Some(mut path) = self.local_free_arrival_route(index, order.destination) else {
            return false;
        };
        let Some(destination) = path.back().copied() else {
            return false;
        };
        let Some(waypoint) = path.pop_front() else {
            return false;
        };
        self.clear_planner(index);
        self.units[index].route = path;
        order.origin = unit.position;
        order.waypoint = waypoint;
        order.destination = destination;
        order.target_tile = destination.tile_floor();
        order.travelled = 0;
        let (x, y) = delta(waypoint, unit.position);
        order.segment_length = crate::game_path::segment_length(x, y);
        self.units[index].order = Some(*order);
        self.index_destination(unit.id);
        true
    }

    pub(crate) fn replace_occupied_arrival(&mut self, index: usize) {
        let _span = self.fine_span("arrival_search");
        // A detached recovery still belongs to its group. Reissuing an
        // ordinary move here would leave that group and discard its final slot.
        // The corridor's rejoin/recovery logic owns its temporary endpoint.
        if self.units[index].formation.is_some() || !self.arrival_slot_occupied(index) {
            return;
        }
        let id = self.units[index].state.id;
        let Some(order) = self.units[index].order else {
            return;
        };
        let destination = order.destination;
        let Ok(free) = self.free_arrival_destination(id, destination) else {
            return;
        };
        if free == destination {
            return;
        }
        // A local replacement must preserve the player's remaining shift queue.
        let queue = self.move_queues.remove(&id);
        let obstruction = self.units[index].obstruction;
        let _ = self.issue_task_move(id, free);
        self.units[index].obstruction = obstruction;
        if let Some(queue) = queue {
            self.move_queues.insert(id, queue);
        }
    }
}
