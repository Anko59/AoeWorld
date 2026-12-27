//! The fast attempt. In a 100-player match nearly every order is a villager's
//! trip of a few tiles, proven with a few hundred units of work. Every order
//! is first polled with `FAST_ROUTE_WORK`: a route, or a proof that there is
//! none, is answered at once. An order its fast attempt cannot settle keeps
//! its frontier and searches on, a slice every tick (no slots since #978).
use crate::game_movement::FAST_ROUTE_WORK;
use crate::game_world::orders::GoalPrecision;
use crate::{GameWorld, MAX_ROUTE_WORK_PER_ORDER, UnitKind};
use aoe_core::{EntityId, PlayerId, TileCoord, WorldPosition};
use aoe_map::{MovementOutcome, RoutePlanner, RoutePlannerPoll};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum MapRoutePlan {
    Outcome(MovementOutcome),
    Segment(aoe_map::Path, Option<RoutePlanner>),
    /// The order waits for its route: the planner when it holds a slot, and
    /// whether its fast attempt was made in full.
    Pending(Option<RoutePlanner>, bool),
    SearchLimit,
    Environment(aoe_map::EnvironmentPageError),
}

/// A worker and the serial fallback start with the same route budget.
fn issue_planner(from: TileCoord, to: TileCoord) -> RoutePlanner {
    RoutePlanner::new(from, to, MAX_ROUTE_WORK_PER_ORDER)
}

/// The fast attempt of an order, made on a worker before the order is given.
#[derive(Debug)]
pub(crate) struct PlannedIssue {
    player: PlayerId,
    kind: UnitKind,
    origin: TileCoord,
    destination: TileCoord,
    planner: RoutePlanner,
    /// `None` when the region layer refused the order without a search.
    result: Option<RoutePlannerPoll>,
}

impl PlannedIssue {
    /// Opened ground blocks no way already found, but may end a refusal.
    pub(crate) fn survives_opening(&self, area: aoe_core::TileRect) -> bool {
        matches!(
            self.result,
            Some(
                RoutePlannerPoll::Pending | RoutePlannerPoll::Path(_) | RoutePlannerPoll::Complete
            )
        ) && !self.planner.opening_invalidates_proof(area)
    }
}

impl GameWorld {
    /// What `next_map_route` would find for a contact order of `id` to
    /// `destination`, or `None` when it would not search.
    pub(crate) fn plan_issue(
        &self,
        id: EntityId,
        destination: WorldPosition,
    ) -> Option<PlannedIssue> {
        let &index = self.lookup.get(&id)?;
        if !self.has_route_navigation() || self.fast_route_budget.is_some() {
            return None;
        }
        let destination = self.config.clamp_ground_position(destination);
        let unit = &self.units[index].state;
        let (kind, player) = (unit.kind, unit.player);
        let (from, to) = (unit.position.tile_floor(), destination.tile_floor());
        if self.moving_to_goal(id, destination, GoalPrecision::Contact)
            || self.recently_unreachable(index, from, to)
            || self
                .navigation_cache
                .peek((kind.is_naval(), player), from, to, FAST_ROUTE_WORK)
                .is_some()
        {
            return None;
        }
        let mut planner = issue_planner(from, to);
        let result = if self.contact_route_disconnected(&mut planner, kind, player) {
            None
        } else {
            self.reuse_region_endpoint_proof(&mut planner, kind, player);
            let result = self.poll_world_route_planner(
                &mut planner,
                FAST_ROUTE_WORK,
                &|| false,
                kind,
                player,
            );
            self.reuse_region_endpoint_proof(&mut planner, kind, player);
            Some(result)
        };
        Some(PlannedIssue {
            player,
            kind,
            origin: from,
            destination: to,
            planner,
            result,
        })
    }

    /// Refilled at the end of every tick, scaled with the tick rate. Route
    /// work has no budget (#978); a test's hold lasts one tick.
    pub(crate) fn refill_route_budgets(&mut self) {
        self.planning_budget.take();
        self.fast_route_budget.take();
    }

    /// Work the next fast attempt may spend.
    pub(crate) fn fast_route_allowance(&self) -> u32 {
        self.fast_route_budget
            .map_or(FAST_ROUTE_WORK, |left| left.min(FAST_ROUTE_WORK))
    }

    /// Polls `planner` with `player`'s fast allowance and charges the work
    /// spent. Returns the poll and whether the allowance was a full one.
    pub(crate) fn poll_fast_route(
        &mut self,
        planner: &mut RoutePlanner,
        kind: UnitKind,
        player: PlayerId,
        planned: Option<RoutePlannerPoll>,
    ) -> (RoutePlannerPoll, bool) {
        let allowance = self.fast_route_allowance();
        if allowance == 0 {
            return (RoutePlannerPoll::Pending, false);
        }
        let before = if planned.is_some() { 0 } else { planner.work() };
        let result = planned.unwrap_or_else(|| {
            let probe = self.planning_probe.clone();
            let _span = probe.as_ref().and_then(|p| p.movement_span("plan_fast"));
            self.reuse_region_endpoint_proof(planner, kind, player);
            let result = self.poll_world_route_planner(planner, allowance, &|| false, kind, player);
            self.reuse_region_endpoint_proof(planner, kind, player);
            result
        });
        let spent = planner.work().saturating_sub(before);
        if before == 0 && spent > 0 {
            self.route_metrics.searches_started += 1;
            self.route_metrics.ship_courses +=
                u64::from(kind.is_naval() && planner.follows_course());
            self.update_load(player, |row| row.route_searches += 1);
            if !kind.is_naval() && self.has_route_navigation() && self.local_approach(planner) {
                self.route_metrics.local_starts += 1;
            }
        }
        if planner.certified_destination().is_some() {
            self.route_metrics
                .sample("certified-nearest", kind, planner);
        }
        self.charge_fast_route(spent);
        self.route_metrics.issue_work += u64::from(spent);
        self.update_load(player, |row| row.route_work += u64::from(spent));
        self.route_metrics
            .count_order_work(self.current_route_work_kind(), spent);
        self.demand_route_work(None, 0, spent);
        let (from, to) = (planner.origin(), planner.destination());
        self.route_metrics
            .attribution
            .work(kind, from, to, 0, spent);
        (result, allowance == FAST_ROUTE_WORK)
    }

    pub(crate) fn charge_fast_route(&mut self, work: u32) {
        if let Some(left) = &mut self.fast_route_budget {
            *left = left.saturating_sub(work);
        }
    }

    /// Records what a fresh planner proved within one poll, keyed by its
    /// origin and destination; a hit then answers the same order exactly as
    /// a fresh search would (see `NavigationCache`).
    pub(crate) fn cache_route(
        &mut self,
        planner: &RoutePlanner,
        kind: UnitKind,
        player: PlayerId,
        outcome: &MovementOutcome,
    ) {
        if planner.can_cache_locally() {
            let _span = self
                .planning_probe
                .as_ref()
                .and_then(|probe| probe.cache_span());
            self.navigation_cache.insert(
                (kind.is_naval(), player),
                planner.origin(),
                planner.destination(),
                planner.work(),
                planner.explored_area(),
                outcome.clone(),
            );
        }
    }

    /// A contact order (a task's work or build spot; reaching a tile
    /// beside it is no use) is asked of the region layer before any search:
    /// one the regions prove disconnected is refused without one (#978).
    pub(crate) fn contact_route_disconnected(
        &self,
        planner: &mut RoutePlanner,
        kind: UnitKind,
        player: PlayerId,
    ) -> bool {
        if kind.is_naval() {
            return self.naval_route_disconnected(planner.origin(), planner.destination());
        }
        // At any distance: the proof floods from both ends and stops at its
        // bound, so a sealed goal is refused here for the price of its pocket.
        let Some(bucket) = aoe_map::LandBucket::for_radius(kind.collision_radius()) else {
            return false;
        };
        let (from, to) = (planner.origin(), planner.destination());
        if self.cached_route_refusal(player, bucket, from, to) {
            return true;
        }
        let disconnected = self.near_route_disconnected(player, bucket, planner);
        if disconnected {
            self.remember_refused_region(kind, player, from, to);
        }
        disconnected
    }

    /// A missing start region proves nothing about the ground the body
    /// can walk back onto (#1040). Ask only on a refusal. A gate's access
    /// belongs to the player and must still be decided by the region layer.
    pub(super) fn blocked_route_start(&self, kind: UnitKind, tile: TileCoord) -> bool {
        !kind.is_naval()
            && !self.economy.gate_tiles.contains_key(&tile)
            && (self.economy.blocked_tiles.contains(&tile)
                || matches!(self.unit_tile_passable(kind, tile, &|| false), Ok(false)))
    }

    pub(crate) fn next_map_route(
        &mut self,
        origin: TileCoord,
        destination: TileCoord,
        kind: UnitKind,
        player: PlayerId,
        precision: Option<GoalPrecision>,
    ) -> Option<MapRoutePlan> {
        if !self.has_route_navigation() {
            return None;
        }
        self.route_metrics.orders += 1;
        let caller = self.route_metrics.caller;
        let issuer = self.current_route_issuer();
        self.route_metrics
            .attribution
            .order(kind, origin, destination, caller);
        let planned = self.combat.planned_issue.take().filter(|plan| {
            plan.player == player
                && plan.kind == kind
                && plan.origin == origin
                && plan.destination == destination
                && matches!(precision, Some(GoalPrecision::Contact))
        });
        let ahead = planned.is_some();
        let (mut planner, planned) = planned.map_or_else(
            || (issue_planner(origin, destination), None),
            |plan| (plan.planner, plan.result),
        );
        // Formations still plan toward the best reachable frontier. An
        // individual area order can do so on its first attempt, or when
        // the cached disconnection still allows a nearby substitute contact.
        let refused = match precision {
            Some(GoalPrecision::Contact) if ahead => planned.is_none(),
            Some(GoalPrecision::Contact) => {
                self.contact_route_disconnected(&mut planner, kind, player)
            }
            Some(GoalPrecision::Area) if !kind.is_naval() => {
                aoe_map::LandBucket::for_radius(kind.collision_radius()).is_some_and(|bucket| {
                    self.cached_route_refusal(player, bucket, origin, destination)
                })
            }
            _ => false,
        };
        if refused {
            // Same answer as the planner's first validation, without
            // starting a search. order_route retries from walkable ground.
            if self.blocked_route_start(kind, origin) {
                return Some(MapRoutePlan::Outcome(MovementOutcome::InvalidDestination));
            }
            self.route_metrics.stuck += 1;
            self.route_metrics
                .attribution
                .failed(kind, origin, destination, 0, 0, caller, issuer);
            return Some(MapRoutePlan::Outcome(MovementOutcome::Unreachable));
        }
        let allowance = self.fast_route_allowance();
        if let Some((outcome, work)) =
            self.navigation_cache
                .get((kind.is_naval(), player), origin, destination, allowance)
        {
            self.charge_fast_route(work);
            self.route_metrics.cache_hits += 1;
            self.route_metrics.solved_at_issue += 1;
            if !matches!(outcome, MovementOutcome::Path(_)) {
                self.route_metrics.attribution.cached_failure(caller);
            }
            return Some(MapRoutePlan::Outcome(outcome));
        }
        self.order_diagnostics.demand[self.order_diagnostics.issuer as usize].route_searches += 1;
        let (result, full) = self.poll_fast_route(&mut planner, kind, player, planned);
        let work = planner.work();
        let reason = super::attribution::failure_reason(&result);
        let fail = |world: &mut Self| {
            world.route_metrics.failed(work);
            world.route_metrics.attribution.failed(
                kind,
                origin,
                destination,
                work,
                reason,
                caller,
                issuer,
            );
        };
        let settled = |world: &mut Self, outcome: MovementOutcome| {
            world.cache_route(&planner, kind, player, &outcome);
            Some(MapRoutePlan::Outcome(outcome))
        };
        match result {
            RoutePlannerPoll::Pending => {
                self.route_metrics.deferred(origin, destination);
                Some(MapRoutePlan::Pending(Some(planner), full))
            }
            RoutePlannerPoll::Path(path) => {
                self.route_metrics.solved_at_issue += 1;
                self.route_metrics.fast_path += 1;
                self.route_metrics.found(work);
                self.route_metrics
                    .attribution
                    .found(kind, origin, destination);
                self.route_metrics.attribution.caller_found(caller, work);
                if planner.is_terminal() && planner.certified_destination().is_none() {
                    settled(self, MovementOutcome::Path(path))
                } else {
                    Some(MapRoutePlan::Segment(path, Some(planner)))
                }
            }
            RoutePlannerPoll::Complete | RoutePlannerPoll::SearchLimit => {
                fail(self);
                Some(MapRoutePlan::SearchLimit)
            }
            RoutePlannerPoll::InvalidDestination => {
                fail(self);
                settled(self, MovementOutcome::InvalidDestination)
            }
            RoutePlannerPoll::Unreachable => {
                if precision.is_some() {
                    self.remember_refused_search(kind, player, &planner);
                }
                fail(self);
                settled(self, MovementOutcome::Unreachable)
            }
            RoutePlannerPoll::Environment(error) => Some(MapRoutePlan::Environment(error)),
        }
    }
}
