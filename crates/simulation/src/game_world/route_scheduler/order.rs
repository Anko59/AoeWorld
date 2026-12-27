//! Issuing a movement order. A refused order changes nothing: the unit keeps
//! its current order *and* the route search already spent on it. (Clearing
//! the search first made every refused order restart a waiting unit's search
//! from nothing, so a unit whose owner kept sending refused orders, as the AI
//! does, waited for its route forever and held a search slot all along.)
mod commute;
use super::issue::MapRoutePlan;
use crate::game_path::{next_waypoint, route_waypoint, segment_length};
use crate::game_world::facing_for;
use crate::game_world::orders::GoalPrecision;
use crate::{GameWorld, GameWorldError, MovementOrder};
use aoe_core::{EntityId, TileCoord, WorldPosition};
use aoe_map::{MovementOutcome, RoutePlanner};
use std::collections::VecDeque;

/// Longest straight trip, in tiles, that is walked without a route search.
const DIRECT_TRIP_TILES: i32 = 8;
/// Bound the static proof for a formation's march to a breach. This covers
/// the AI's ordinary attack hops without walking an entire long route here.
const DIRECT_BREACH_TILES: i32 = 64;
/// How long (ticks, 10 s at 20 Hz) an unreachable verdict is remembered.
const UNREACHABLE_MEMO_TICKS: u64 = 200;

/// Where a new order starts: the first waypoint, the planned tiles after it,
/// the planner that continues the route, whether it still waits for one, and
/// whether its fast attempt was made in full.
pub(crate) type OrderRoute = (
    WorldPosition,
    VecDeque<WorldPosition>,
    Option<RoutePlanner>,
    bool,
    bool,
);

impl GameWorld {
    /// Filter a validated drop-off tile using an existing failure or a sealed
    /// source component. Retain the ordinary failure's budget, memo and order
    /// side effects; an unaffordable proof must still use normal admission.
    #[track_caller]
    pub(crate) fn reject_known_unreachable_task_move(
        &mut self,
        id: EntityId,
        tile: TileCoord,
        pocket: Option<&aoe_map::RouteOriginPocket>,
    ) -> bool {
        let Some(&index) = self.lookup.get(&id) else {
            return false;
        };
        let unit = self.units[index].state;
        if unit.hp == 0 || self.embarked(id) {
            return false;
        }
        let origin = unit.position.tile_floor();
        if self.recently_unreachable(index, origin, tile) {
            return true;
        }
        if !self.has_route_navigation() {
            return false;
        }
        // As a task move would: refused by the region layer, with no search
        // and no charge, once the tile itself admits the unit.
        if self
            .unit_tile_passable(unit.kind, tile, &|| false)
            .unwrap_or(false)
            && self.route_tile_admitted(unit.player, tile)
            && self.contact_route_disconnected(
                // Only asked, never polled: it needs no work bound.
                &mut aoe_map::RoutePlanner::new(origin, tile, 0),
                unit.kind,
                unit.player,
            )
            && !self.blocked_route_start(unit.kind, origin)
        {
            let caller = Some(std::panic::Location::caller());
            self.units[index].route_renewals = 0;
            self.units[index].route_caller = caller;
            self.route_metrics.caller = caller;
            self.remember_unreachable(index, tile);
            return true;
        }
        let allowance = self.fast_route_allowance();
        let work = match self.navigation_cache.peek(
            (unit.kind.is_naval(), unit.player),
            origin,
            tile,
            allowance,
        ) {
            Some((aoe_map::MovementOutcome::Unreachable, work)) => work,
            Some(_) => return false,
            None => {
                let Some(pocket) = pocket.filter(|p| p.origin() == origin) else {
                    return false;
                };
                let Some(work) = pocket.failure_work(tile) else {
                    return false;
                };
                // A fresh poll with exactly this much allowance can suspend
                // before observing its exhausted queue. Preserve that boundary.
                if work >= allowance {
                    return false;
                }
                work
            }
        };
        let cached =
            self.navigation_cache
                .get((unit.kind.is_naval(), unit.player), origin, tile, allowance);
        if cached.is_none() {
            let Some(pocket) = pocket else { return false };
            self.navigation_cache.insert(
                (unit.kind.is_naval(), unit.player),
                origin,
                tile,
                work,
                pocket.explored_area(tile),
                aoe_map::MovementOutcome::Unreachable,
            );
        }
        self.charge_fast_route(work);
        self.units[index].route_renewals = 0;
        let caller = Some(std::panic::Location::caller());
        self.units[index].route_caller = caller;
        self.route_metrics.caller = caller;
        self.remember_unreachable(index, tile);
        true
    }

    #[track_caller]
    pub(crate) fn issue_move_goal(
        &mut self,
        id: EntityId,
        destination: WorldPosition,
        precision: GoalPrecision,
    ) -> Result<bool, GameWorldError> {
        self.issue_destination(id, destination, precision, false)
    }

    #[track_caller]
    pub(crate) fn issue_commute(
        &mut self,
        id: EntityId,
        destination: WorldPosition,
    ) -> Result<bool, GameWorldError> {
        self.issue_destination(id, destination, GoalPrecision::Contact, true)
    }

    #[track_caller]
    fn issue_destination(
        &mut self,
        id: EntityId,
        destination: WorldPosition,
        precision: GoalPrecision,
        commute: bool,
    ) -> Result<bool, GameWorldError> {
        let index = *self.lookup.get(&id).ok_or(GameWorldError::UnknownEntity)?;
        if self.units[index].state.hp == 0 || self.embarked(id) {
            return Err(GameWorldError::UnknownEntity);
        }
        // Snap into the legal edge band (as on dev), keeping the exact point:
        // radius movement honours positions inside a tile.
        let destination = self.config.clamp_ground_position(destination);
        self.demand_attempt(id, destination);
        let kind = self.units[index].state.kind;
        let passable = self
            .unit_tile_passable(kind, destination.tile_floor(), &|| false)
            .map_err(GameWorldError::Environment)?;
        if !passable
            || !self.route_tile_admitted(self.units[index].state.player, destination.tile_floor())
        {
            return Err(GameWorldError::InvalidPosition);
        }
        // Keep the existing route, search frontier, deadline and queued waypoints.
        if self.moving_to_goal(id, destination, precision) {
            self.demand_retained();
            return Ok(true);
        }
        self.interrupt_ride(index);
        let stands = self.units[index].state.position.tile_floor();
        if self.recently_unreachable(index, stands, destination.tile_floor()) {
            return Err(GameWorldError::Unreachable);
        }
        let trip = self.interrupt_commute(index);
        let origin = self.units[index].state.position;
        if origin == destination {
            self.economy.commuting.remove(&id);
            self.combat.quiet.wake(id);
            self.combat.healing.wake(id);
            self.leave_group(id);
            self.discard_move_queue_for_order(id);
            self.clear_planner(index);
            self.set_movement_error(index, None);
            self.units[index].order = None;
            self.economy.gatherers.wake_walking(id);
            self.units[index].obstruction = None;
            self.units[index].route.clear();
            self.units[index].state.moving = false;
            self.units[index].state.planning = false;
            self.index_destination(id);
            return Ok(false);
        }
        // The current planner is set aside, not dropped: its slot is free
        // while the new route is planned, and it comes back if that fails.
        let previous = self.take_planner(index);
        let previous_caller = self.units[index].route_caller;
        let appointment = if commute {
            self.arrival_tick(index, destination)
        } else {
            None
        };
        let routed = if appointment.is_some() {
            Ok((destination, VecDeque::new(), None, false, true))
        } else {
            self.order_route(index, origin, destination, false, Some(precision))
        };
        let (waypoint, route, planner, planning, fast_tried) = match routed {
            Ok(route) => route,
            Err(error) => {
                self.units[index].route_caller = previous_caller;
                self.store_planner(index, previous);
                self.resume_commute(index, trip);
                if error == GameWorldError::Unreachable {
                    self.remember_unreachable(index, destination.tile_floor());
                }
                return Err(error);
            }
        };
        self.economy.commuting.remove(&id);
        if let Some(due) = appointment {
            self.economy.commuting.insert(id, (due, destination));
            self.route_metrics.commute_starts += 1;
        }
        self.pack_for_move(index);
        self.demand_accepted(id, destination);
        let speed_carry = self.units[index].order.map_or(0, |order| order.speed_carry);
        self.combat.quiet.wake(id);
        self.combat.healing.wake(id);
        let caller = self.units[index].route_caller;
        self.units[index].route_caller = previous_caller;
        self.invalidate_route_planner(index);
        self.leave_group(id);
        self.discard_route_lookahead(index);
        self.discard_move_queue_for_order(id);
        let dx = i64::from(waypoint.x) - i64::from(origin.x);
        let dy = i64::from(waypoint.y) - i64::from(origin.y);
        let stationary = kind.is_trebuchet() && self.trebuchet_transforming(id);
        self.set_movement_error(index, None);
        let issuer = self.current_route_issuer();
        let work_kind = self.current_route_work_kind();
        let unit = &mut self.units[index];
        unit.route_caller = caller;
        unit.route_issuer = issuer;
        unit.route_work_kind = work_kind;
        unit.obstruction = None;
        unit.state.previous_position = origin;
        if !stationary {
            unit.state.facing = facing_for(dx, dy, unit.state.facing);
        }
        unit.state.moving = !planning;
        unit.state.planning = planning;
        unit.planning_since = self.tick.0;
        unit.fast_route_tried = fast_tried;
        unit.route = route;
        unit.order = Some(MovementOrder {
            origin,
            destination,
            waypoint,
            target_tile: destination.tile_floor(),
            segment_length: segment_length(dx, dy),
            travelled: 0,
            speed_carry,
        });
        self.store_planner(index, planner);
        self.active_movers.insert(id);
        self.index_destination(id);
        Ok(true)
    }

    /// Remembers that the unit, where it stands, could not get to `target`.
    pub(crate) fn remember_unreachable(&mut self, index: usize, target: TileCoord) {
        let at = self.units[index].state.position.tile_floor();
        self.units[index].unreachable_memo = Some((at, target, self.tick.0));
        let id = self.units[index].state.id;
        self.collision_subscribers.memos.insert(id);
    }

    /// True when the unit, still where it stood, was refused `target` in the
    /// last `UNREACHABLE_MEMO_TICKS` and no ground has opened since.
    /// A chase or a re-sent order to the same unreachable spot (a soldier
    /// facing an enemy across a river re-plans every second) is refused at
    /// once instead of costing a whole fast attempt each time.
    pub(super) fn recently_unreachable(
        &self,
        index: usize,
        from: TileCoord,
        target: TileCoord,
    ) -> bool {
        self.units[index]
            .unreachable_memo
            .is_some_and(|(at, to, tick)| {
                at == from
                    && to == target
                    && self.tick.0.saturating_sub(tick) < self.config.ticks(UNREACHABLE_MEMO_TICKS)
            })
    }

    /// Where a route from `at` starts: `at` itself, or, when a land body
    /// stands over the edge of a tile no route can start from (the water
    /// beside a bridge deck, #1040), the nearest point just inside a
    /// passable tile it overlaps, or the nearest walkable tile's centre when
    /// it stands deeper. Otherwise every search from there fails.
    pub(crate) fn route_origin(&self, kind: crate::UnitKind, at: WorldPosition) -> WorldPosition {
        let passable = |tile: TileCoord| {
            !self.economy.blocked_tiles.contains(&tile)
                && self
                    .unit_tile_passable(kind, tile, &|| false)
                    .unwrap_or(false)
        };
        let here = at.tile_floor();
        if kind.is_naval() || passable(here) {
            return at;
        }
        let reach = i64::from(kind.terrain_radius()).pow(2);
        let mut best = None;
        for (dx, dy) in aoe_map::RegionChunk::STEP_OFFSETS {
            let tile = TileCoord::new(here.x + dx, here.y + dy);
            if !passable(tile) {
                continue;
            }
            let inside = WorldPosition::new(
                at.x.clamp(tile.x * 1024, tile.x * 1024 + 1023),
                at.y.clamp(tile.y * 1024, tile.y * 1024 + 1023),
            );
            let (x, y) = (i64::from(inside.x - at.x), i64::from(inside.y - at.y));
            let key = (x * x + y * y, tile.y, tile.x);
            if key.0 <= reach && best.is_none_or(|(old, _)| key < old) {
                best = Some((key, inside));
            }
        }
        // A body further in (an older save, a foundation) walks back onto
        // the nearest ground first; its route starts there.
        best.map_or_else(
            || self.nearest_ground(kind, at).unwrap_or(at),
            |(_, inside)| inside,
        )
    }

    #[track_caller]
    pub(crate) fn order_route(
        &mut self,
        index: usize,
        origin: WorldPosition,
        destination: WorldPosition,
        breach_approach: bool,
        precision: Option<GoalPrecision>,
    ) -> Result<OrderRoute, GameWorldError> {
        self.order_diagnostics.demand[self.order_diagnostics.issuer as usize].route_requests += 1;
        let caller = Some(std::panic::Location::caller());
        self.route_metrics.caller = caller;
        self.units[index].route_caller = caller;
        self.units[index].route_renewals = 0;
        if let Some((waypoint, route)) =
            self.take_saved_waypoints(self.units[index].state.id, origin, destination)
        {
            return Ok((waypoint, route, None, false, false));
        }
        let (kind, player) = (self.units[index].state.kind, self.units[index].state.player);
        let target_tile = destination.tile_floor();
        if breach_approach
            && self
                .straight_walk_clear(kind, origin, destination, DIRECT_BREACH_TILES)
                .0
        {
            return Ok((destination, VecDeque::new(), None, false, false));
        }
        Ok(
            match self.next_map_route(origin.tile_floor(), target_tile, kind, player, precision) {
                Some(MapRoutePlan::Outcome(MovementOutcome::Path(path))) => {
                    let (waypoint, route) = route_waypoint(path.tiles, origin, destination)?;
                    (waypoint, route, None, false, false)
                }
                Some(MapRoutePlan::Segment(path, planner)) => {
                    let (waypoint, route) = route_waypoint(path.tiles, origin, destination)?;
                    (waypoint, route, planner, false, false)
                }
                Some(MapRoutePlan::Outcome(MovementOutcome::InvalidDestination)) => {
                    // An origin over the edge of a tile no route starts from
                    // (#1040) is retried once from the tile the body overlaps.
                    let start = self.route_origin(kind, origin);
                    if start != origin {
                        return self.order_route(
                            index,
                            start,
                            destination,
                            breach_approach,
                            precision,
                        );
                    }
                    return Err(GameWorldError::InvalidPosition);
                }
                Some(MapRoutePlan::Outcome(MovementOutcome::Unreachable)) => {
                    return Err(GameWorldError::Unreachable);
                }
                Some(MapRoutePlan::Outcome(MovementOutcome::BudgetExceeded))
                | Some(MapRoutePlan::SearchLimit) => {
                    return Err(GameWorldError::PathBudgetExceeded);
                }
                // A short land trip along a clear straight line does not wait
                // for a search. On the scoreboard save most orders deferred at
                // issue were villagers' trips of four tiles or less, queued
                // behind other orders' searches.
                Some(MapRoutePlan::Pending(planner, fast_tried))
                    if kind.is_naval()
                        || !self
                            .straight_walk_clear(kind, origin, destination, DIRECT_TRIP_TILES)
                            .0 =>
                {
                    (origin, VecDeque::new(), planner, true, fast_tried)
                }
                Some(MapRoutePlan::Pending(..)) => {
                    (destination, VecDeque::new(), None, false, false)
                }
                Some(MapRoutePlan::Environment(error)) => {
                    return Err(GameWorldError::Environment(error));
                }
                None => (
                    next_waypoint(origin, target_tile, destination),
                    VecDeque::new(),
                    None,
                    false,
                    false,
                ),
            },
        )
    }
}
