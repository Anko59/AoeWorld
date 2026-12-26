//! Short-range unit obstruction complements the shared static route planner.
//! Fine collision cells bound every probe; full refinements share a tick budget.
use super::collision::{Around, Neighborhood, SweepContext};
use super::fast_paths::Stopper;
use crate::{GameWorld, MovementOrder, UnitTask};
use aoe_core::WorldPosition;

mod arrival;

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

    /// `told` is who stopped this step when a worker proposed it, if a body did.
    pub(crate) fn refine_occupied_step(
        &mut self,
        index: usize,
        order: &mut MovementOrder,
        proposed: WorldPosition,
        step: u32,
        told: Option<aoe_core::EntityId>,
    ) -> (WorldPosition, bool) {
        let unit = self.units[index].state;
        let stopper = Stopper::new(told.or(self.last_stopper(index)));
        if self.straight_step_clear(index, proposed, &stopper) {
            return (proposed, false);
        }
        // A foundation can invalidate the next static waypoint while the body
        // still lies in the preceding tile. Return that route to the fair
        // scheduler instead of mistaking the new wall for temporary traffic. So
        // does a crowd that pushed the body off its line at a bend: its straight
        // way now leads into the wall, and waiting does not open it.
        if self.local_retry(unit.id)
            && (self
                .economy
                .blocked_tiles
                .contains(&order.waypoint.tile_floor())
                || !self
                    .unit_tile_passable(unit.kind, order.waypoint.tile_floor(), &|| false)
                    .unwrap_or(false)
                || self.pressed_off_its_line(index, order.waypoint))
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
        self.record_unit_obstruction(index);
        if let Some(obstruction) = &mut self.units.unreported(index).obstruction {
            obstruction.stopper = stopper.get();
        }
        let retry = self.take_local_retry(index);
        let blocked = self.units[index].obstruction.map_or(0, |o| o.blocked);
        let arrival_first = blocked >= 48;
        let mut boxed = false;
        // An arrival tried first and refused is not tried again: a refused
        // refinement changes nothing it reads.
        if retry
            && blocked >= 8
            && (arrival_first && self.refine_free_arrival(index, order, &mut boxed)
                || self.refine_unit_route(index, order, &mut boxed)
                || !arrival_first && self.refine_free_arrival(index, order, &mut boxed))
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
            && self.skip_keeps_route(index, order.waypoint)
        {
            // Refine past an occupied intermediate tile, retaining the static
            // route's next waypoint and certified planner continuation.
            return (unit.position, true);
        }
        // Work approaches and overlapping spawns need continuous small steps
        // to fan out. Their blocked-tick budget still bounds these attempts;
        // separated ordinary traffic gets one sidestep per retry. A long
        // block backs off between sidestep rounds and waits in place.
        let position = if self.sidestep_due(index) {
            self.avoid_unit_step(index, proposed)
        } else {
            unit.position
        };
        order.origin = position;
        let (dx, dy) = delta(order.waypoint, position);
        order.segment_length = crate::game_path::segment_length(dx, dy);
        order.travelled = 0;
        let (dx, dy) = delta(position, unit.position);
        self.units[index].state.facing = super::facing_for(dx, dy, unit.facing);
        (position, false)
    }

    /// Whether a land unit alone and long blocked has a wall on its straight way.
    fn pressed_off_its_line(&self, index: usize, waypoint: WorldPosition) -> bool {
        let stored = &self.units[index];
        let unit = stored.state;
        stored.formation.is_none()
            && !unit.kind.is_naval()
            && stored
                .obstruction
                .is_some_and(|o| o.blocked >= 2 * super::settling::PASS_AFTER_TICKS)
            && !self.near_deck(unit.position)
            && !self.near_deck(waypoint)
            && !self.ride_segment_clear(unit.kind, unit.position, waypoint)
    }

    /// Past an occupied waypoint the unit walks straight to the next. At a bend
    /// between walls that line leads into the wall: a crowd that skips the bend
    /// presses into its corner until all give up, and then stands in the way.
    /// Around a deck the waypoints are its only way on: the step past an occupied
    /// one must be an edge of the route's tile graph. Skipping a deck's mouth from
    /// beside it leaves a straight step off the deck's side, refused for ever.
    fn skip_keeps_route(&self, index: usize, waypoint: WorldPosition) -> bool {
        let unit = self.units[index].state;
        let Some(&next) = self.units[index].route.front() else {
            return true;
        };
        let on_deck = [unit.position, waypoint, next].map(|at| self.near_deck(at));
        if on_deck == [false; 3] {
            return unit.kind.is_naval() || self.ride_segment_clear(unit.kind, unit.position, next);
        }
        // Along the deck the straight step stays on the way.
        if on_deck == [true; 3] {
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
        neighbors: &Neighborhood<'_>,
    ) -> bool {
        let _span = self.fine_span("body_sweep");
        let clear = self.collision_sweep_impl::<true>(
            index,
            from,
            to,
            false,
            repairing_spawn,
            SweepContext {
                neighbors: Some(neighbors),
                ..SweepContext::default()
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

    /// `around` are the bodies the steps of one decision may run into, looked up
    /// once. A step they refuse is refused by its own sweep too; one they let
    /// pass is swept, which also judges the bodies the unit already overlaps.
    fn neighborhood_step_clear(
        &self,
        index: usize,
        from: WorldPosition,
        to: WorldPosition,
        neighbors: &Neighborhood<'_>,
        around: Option<&Around>,
    ) -> bool {
        if from == to {
            return true;
        }
        let _span = self.fine_span("avoidance_query");
        if around.is_some_and(|around| !self.step_around_clear(index, to, around)) {
            if let Some(full) = self.sweep_oracle(index, from, to, false, false, None) {
                assert!(!full, "a step looked up and refused passes its sweep");
            }
            return false;
        }
        self.collision_sweep_neighborhood(index, from, to, false, neighbors)
            && self.body_step_clear(self.units[index].state.kind, from, to)
    }

    /// Fixed-angle right-hand sidesteps, then the other side, then a wait.
    /// No whole movement credit is retained while blocked. Terrain is checked
    /// for every candidate, so avoidance cannot cut a tree/building corner.
    pub(crate) fn avoid_unit_step(
        &mut self,
        index: usize,
        proposed: WorldPosition,
    ) -> WorldPosition {
        let _span = self.fine_span("sidestep");
        let unit = self.units[index].state;
        let from = unit.position;
        if self.config.valid_ground_position(proposed)
            && self.straight_step_clear(index, proposed, &Stopper::new(self.last_stopper(index)))
            && self
                .unit_position_step_clear(unit.kind, from, proposed)
                .unwrap_or(false)
            && self.building_step_clear(from.tile_floor(), proposed.tile_floor())
        {
            return proposed;
        }
        let (dx, dy) = delta(proposed, from);
        let budget = (dx * dx + dy * dy).isqrt();
        if budget == 0 {
            return from;
        }
        if let Some(next) = self.water_head_on_step(index, proposed) {
            return next;
        }
        // No relocation occurs until this decision returns. Reuse each cell's
        // cyclic sample across angles, never across another actor's step.
        let neighbors = self.collisions.neighborhood(
            from,
            unit.kind.is_naval(),
            self.tick.0.wrapping_add(u64::from(unit.id.0)),
        );
        let side = self.units[index].obstruction.map_or(1, |o| o.side) as i64;
        let yield_back = self.units[index]
            .obstruction
            .is_some_and(|o| o.blocked >= 32);
        // A body blocked this long tries up to eight steps, most of them refused:
        // it looks up once whom they may run into. Earlier it tries four, often
        // with the first one free. Plain traffic may pass others by now, which
        // only a sweep can tell.
        let around = (yield_back && unit.task != UnitTask::Moving)
            .then(|| self.bodies_around(index, budget as i32, &neighbors))
            .flatten();
        // Traffic also needs the wider probes to leave fractional parking
        // wedges. Combat pursuits retain their established sidestep policy;
        // independent traffic still has no corridor-only lateral refinement.
        let wide_escape =
            yield_back && (self.units[index].formation.is_some() || unit.attack_target.is_none());
        let (rx, ry) = (-dy * side, dx * side);
        // A quarter turn keeps the length, so the eight steps have three
        // lengths between them. Zero marks a step that is not tried.
        let length = |x, y| i64::from(crate::game_path::segment_length(x, y));
        let straight = length(dx, dy);
        let diagonal = length(dx + rx, dy + ry);
        let wide = if wide_escape {
            length(2 * rx - dx, 2 * ry - dy)
        } else {
            0
        };
        let (back, slant) = if yield_back {
            (straight, diagonal)
        } else {
            (0, 0)
        };
        for (x, y, length) in [
            (dx + rx, dy + ry, diagonal),
            (rx, ry, straight),
            (dx - rx, dy - ry, diagonal),
            (-rx, -ry, straight),
            (rx - dx, ry - dy, slant),
            (2 * rx - dx, 2 * ry - dy, wide),
            (-dx - 2 * rx, -dy - 2 * ry, wide),
            (-dx, -dy, back),
        ] {
            if length == 0 || (x == 0 && y == 0) {
                continue;
            }
            let next = WorldPosition::new(
                from.x + (x * budget / length) as i32,
                from.y + (y * budget / length) as i32,
            );
            if next != from
                && self.config.valid_ground_position(next)
                && self.neighborhood_step_clear(index, from, next, &neighbors, around.as_ref())
                && self
                    .unit_position_step_clear(unit.kind, from, next)
                    .unwrap_or(false)
                && self.building_step_clear(from.tile_floor(), next.tile_floor())
            {
                if self.units[index].formation.is_some() {
                    let cross = dx * i64::from(next.y - from.y) - dy * i64::from(next.x - from.x);
                    if cross != 0
                        && let Some(obstruction) = &mut self.units[index].obstruction
                    {
                        // Remember the side actually taken, including fallback
                        // to the other side; do not try to undo it next tick.
                        obstruction.side = cross.signum() as i8;
                    }
                }
                return next;
            }
        }
        from
    }
}

#[cfg(test)]
mod tests;
