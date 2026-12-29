//! Route searches are polled in rotating player order, near before far.
//! Each gets its own slice (#978). Only an explicit test hold is shared
//! between players and then between their waiting units.
use super::GameWorld;
use crate::{GameWorldError, MAX_ROUTE_WORK_PER_ORDER};
use aoe_core::{EntityId, PlayerId};
use aoe_map::RoutePlanner;
use std::collections::BTreeMap;

/// Reference ticks over which a restore's waiting routes are asked: in one
/// tick, asia14's ~5,850 restored carriers cost 150-190 G instructions.
const RESTORED_ROUTE_SPREAD_TICKS: u64 = 60;
/// Reference ticks a shared portal route is kept for later orders.
const PORTAL_ANSWER_TICKS: u64 = 300;

mod accounting;
mod attribution;
mod batch;
mod deadline;
mod fast;
mod fields;
mod group_end;
pub(crate) mod issue;
mod metrics;
mod naval;
mod order;
mod passes;
mod queue;
mod regions;
pub use accounting::RouteSchedulerStats;
pub(crate) use attribution::{LookaheadWork, RouteWorkKind};
pub use attribution::{
    ROUTE_CATEGORIES, ROUTE_DISTANCES, ROUTE_FAILURES, RouteAttribution, RouteCaller, RouteClass,
};
#[cfg(test)]
pub(crate) use deadline::NEAR_ROUTE_ANSWER_TICKS;
pub(crate) use fields::RouteGuides;
pub use metrics::{
    COLUMN_SPANS, GATHER_SPANS, PLANNING_SPANS, PlanningProbe, RouteMetrics, SPACING_SPANS,
};
pub(crate) use metrics::{GroupWork, PlanningMeasurement};
pub use passes::{PASS_NAMES, PassCount};
pub(crate) use passes::{Pass, Passes};
pub use queue::{ROUTE_REACH, ROUTE_REQUESTERS, RouteQueueBreakdown, RouteQueueCell};
pub(crate) use regions::NoWay;
pub(crate) use regions::RegionAnswers;

/// Work one search is given each tick it waits. Every waiting search gets
/// this slice every tick, never refused or queued, so a route of a few
/// thousand tiles is found in its first tick, while a hopeless search
/// spreads its whole order bound (12.8M) over about 200 ticks instead of
/// stalling one tick for seconds (5x replay: 95G instructions in one tick).
/// Record threshold: unit
pub(crate) const ROUTE_SLICE_WORK: u32 = 65_536;

/// Work between two looks for a region proof the planner asks for mid-leg.
/// A search still runs to its whole allowance in one tick; it is polled in
/// steps of this so a connectivity question the region layer can answer is
/// never left to the planner's own portal flood.
pub(crate) const REGION_PROOF_STEP: u32 = 16_384;
/// A route whose ends are farther apart than this (Chebyshev tiles) is far:
/// it is served in its own class, after the near ones, so a scout riding
/// across the map or an army sent to sealed-off ground never goes before a
/// villager's trip of a few dozen tiles.
pub(crate) const NEAR_ROUTE_TILES: i32 = 64;

/// True when a route from `from` to `to` is far.
pub(crate) fn far_route(from: aoe_core::TileCoord, to: aoe_core::TileCoord) -> bool {
    (from.x - to.x).abs().max((from.y - to.y).abs()) > NEAR_ROUTE_TILES
}

/// A fresh planner for `order`'s current leg.
fn order_planner(order: &super::MovementOrder) -> RoutePlanner {
    leg_planner(order.waypoint.tile_floor(), order.target_tile)
}

/// A fresh planner for a leg from `from` to `to`.
pub(crate) fn leg_planner(from: aoe_core::TileCoord, to: aoe_core::TileCoord) -> RoutePlanner {
    RoutePlanner::new(from, to, MAX_ROUTE_WORK_PER_ORDER)
}

fn far_planner(planner: &RoutePlanner) -> bool {
    far_route(planner.origin(), planner.destination())
}

impl GameWorld {
    /// Drops the search; the route already emitted stays and is walked, so
    /// only look-ahead work not yet emitted is booked as unwalked. A new
    /// order drops the route and books the rest (`discard_route_lookahead`).
    pub(crate) fn clear_planner(&mut self, index: usize) {
        self.invalidate_route_planner(index);
    }

    pub(crate) fn store_planner(&mut self, index: usize, planner: Option<RoutePlanner>) {
        if self.units[index].planner.is_some() {
            self.invalidate_route_planner(index);
        }
        if let Some(held) = &planner {
            let id = self.units[index].state.id;
            self.collision_subscribers
                .planners
                .insert(id, held.planned_steps_area());
        }
        self.units[index].planner = planner.map(Box::new);
    }

    pub(crate) fn take_planner(&mut self, index: usize) -> Option<RoutePlanner> {
        let planner = self.units[index].planner.take()?;
        let id = self.units[index].state.id;
        self.collision_subscribers.planners.remove(&id);
        Some(*planner)
    }

    /// True while the unit's order waits for its route search: a repath
    /// now would throw that search away and start it again.
    pub(crate) fn waiting_for_route(&self, index: usize) -> bool {
        let unit = &self.units[index];
        unit.state.planning && unit.order.is_some() && unit.route.is_empty()
    }

    /// A probe run's row 4 (`UnwatchedProbe::NoEconomy`): no route is
    /// searched for a villager no person watches.
    pub(crate) fn villager_route_stops(&self, index: usize) -> bool {
        let unit = &self.units[index].state;
        unit.kind == crate::UnitKind::Villager
            && self.unwatched_economy_stops(unit.position.tile_floor())
    }

    /// Spreads the routes a restore asked for over the next
    /// `RESTORED_ROUTE_SPREAD_TICKS`, each unit on its own phase, as offices
    /// keep a cadence: a loaded save costs no storm of searches. The units
    /// wait where they stand; one due this tick is served at once.
    pub(crate) fn stagger_restored_routes(&mut self) {
        let spread = self.config.ticks(RESTORED_ROUTE_SPREAD_TICKS).max(1);
        let now = self.tick.0;
        self.restored_routes.clear();
        for index in 0..self.units.len() {
            let unit = &self.units[index];
            if unit.order.is_some() && unit.state.planning && unit.route.is_empty() {
                let id = unit.state.id;
                let due = now + u64::from(id.0) % spread;
                self.units.unreported(index).route_work_kind = RouteWorkKind::Restored;
                if due > now {
                    self.restored_routes.insert(id, due);
                }
            }
        }
    }

    /// Serves waiting units before movement. Only a test can limit this pass
    /// and leave a finite remainder for planning ahead.
    #[inline(never)] // a symbol of its own for the Callgrind stage counters
    pub(crate) fn serve_route_searches(
        &mut self,
        budget: impl Into<Option<u32>>,
        changed: &mut Vec<EntityId>,
    ) -> Option<u32> {
        let mut budget = budget.into();
        let probe = self.planning_probe.clone();
        let _span = probe.as_ref().and_then(|p| p.movement_span("plan_serve"));
        // Allocate between players before prioritizing a player's near work:
        // sustained near demand must never consume another player's far share.
        let mut waiting = BTreeMap::<PlayerId, Vec<EntityId>>::new();
        let mut expired = Vec::new();
        let now = self.tick.0;
        self.restored_routes.retain(|_, due| *due > now);
        let keep = self.config.ticks(PORTAL_ANSWER_TICKS);
        self.portal_answers.forget_before(now.saturating_sub(keep));
        self.forget_answered_sleepers();
        let ids = self.route_waiters();
        let route_waiter_scanned = ids.len();
        // Most movers are under way: the ones that wait are picked out on
        // workers, then taken in id order.
        let world = &*self;
        let waits = |&id: &EntityId| {
            let index = *world.lookup.get(&id)?;
            let unit = &world.units[index];
            (unit.state.planning
                && unit.order.is_some()
                && unit.route.is_empty()
                && !world.villager_route_stops(index)
                && !world.restored_routes.contains_key(&id)
                && unit
                    .planner
                    .as_deref()
                    .is_none_or(|planner| !planner.has_route_continuation()))
            .then(|| (id, unit.state.player, world.route_wait_expired(index)))
        };
        let found = crate::game_world::parallel::scan(&ids, waits);
        for (id, player, over) in found.into_iter().flatten() {
            if over {
                expired.push(id);
            } else {
                waiting.entry(player).or_default().push(id);
            }
        }
        self.passes.record(
            crate::game_world::Pass::RouteWaiterScan,
            route_waiter_scanned,
        );
        self.expire_route_waits(&expired, changed);
        self.serve_from_fields(&mut waiting, &mut budget, changed);
        let spent = self.serve_far_groups(&waiting, changed);
        self.serve_waiting(waiting, budget.map(|n| n.saturating_sub(spent)), changed)
    }

    fn serve_waiting(
        &mut self,
        mut waiting: BTreeMap<PlayerId, Vec<EntityId>>,
        mut budget: Option<u32>,
        changed: &mut Vec<EntityId>,
    ) -> Option<u32> {
        if waiting.is_empty() {
            return budget;
        }
        // A unit that already holds a search keeps its frontier; it is served
        // before the player's units that have none yet.
        for ids in waiting.values_mut() {
            // Then the longest waiting first: by id, a busy player's newest
            // units were never reached and their wait grew without bound.
            ids.sort_by_key(|id| {
                let held = self
                    .lookup
                    .get(id)
                    .is_some_and(|&index| self.units[index].planner.is_some());
                let unit = &self.units[self.lookup[id]];
                (!held, unit.planning_since, *id)
            });
        }
        // Fast work is its own budget. Offer it to near orders before a
        // far frontier can consume it, while fair work stays player-first.
        self.serve_fast_near_routes(&waiting, changed);
        for ids in waiting.values_mut() {
            ids.retain(|id| {
                self.lookup
                    .get(id)
                    .is_some_and(|&index| self.waiting_for_route(index))
            });
        }
        waiting.retain(|_, ids| !ids.is_empty());
        if waiting.is_empty() {
            return budget;
        }
        let players = waiting.into_iter().collect::<Vec<_>>();
        let (searches, visits) = self.prepare_round(&players, &mut budget);
        let done = self.run_searches(searches, changed);
        for (id, far, search) in visits {
            if let Some(left) = &mut budget
                && let Some(&(_, _, charged, spent)) = search.and_then(|at| done.get(at))
            {
                *left += charged.saturating_sub(spent);
            }
            self.end_disconnected_near_route(id, far, changed);
        }
        budget
    }

    fn prepare_round(
        &mut self,
        players: &[(PlayerId, Vec<EntityId>)],
        budget: &mut Option<u32>,
    ) -> batch::Batch {
        let start = (self.tick.0 % players.len() as u64) as usize;
        // Every player's searches are chosen and charged first, in turn
        // order, then polled together on workers and finished in that order.
        let mut batch = (Vec::new(), Vec::new());
        for turn in 0..players.len() {
            let (player, ids) = &players[(start + turn) % players.len()];
            let mut share = budget.as_mut().map(|left| {
                let players_left = (players.len() - turn) as u32;
                let share = (*left / players_left).max(u32::from(*left > 0));
                *left -= share;
                share
            });
            let (far, near): (Vec<_>, Vec<_>) = ids
                .iter()
                .copied()
                .partition(|id| self.waits_for_far_route(self.lookup[id]));
            let reserve = share.filter(|_| !far.is_empty()).unwrap_or_default() / 4;
            if let Some(n) = &mut share {
                *n -= reserve;
            }
            self.prepare_route_class((*player, false), &near, &mut share, &mut batch);
            if let Some(n) = &mut share {
                *n += reserve;
            }
            self.prepare_route_class((*player, true), &far, &mut share, &mut batch);
            if let (Some(left), Some(unspent)) = (budget.as_mut(), share) {
                *left += unspent;
            }
        }
        batch
    }

    fn prepare_route_class(
        &mut self,
        (player, far): (PlayerId, bool),
        ids: &[EntityId],
        share: &mut Option<u32>,
        (searches, visits): &mut batch::Batch,
    ) {
        for (position, &id) in ids.iter().enumerate() {
            let allowance = match *share {
                None => ROUTE_SLICE_WORK,
                Some(0) => 0,
                Some(left) => (left / (ids.len() - position) as u32).clamp(1, ROUTE_SLICE_WORK),
            };
            let search = self.prepare_search(player, id, allowance);
            visits.push((id, far, search.as_ref().map(|_| searches.len())));
            if let Some(search) = search {
                if let Some(left) = share {
                    *left -= search.fair_charge();
                }
                searches.push(search);
            }
        }
    }

    /// Ends a unit's movement order after its route search failed.
    pub(crate) fn stop_route(&mut self, index: usize, error: Option<GameWorldError>) {
        if error == Some(GameWorldError::Unreachable)
            && let Some(order) = self.units[index].order
        {
            self.remember_unreachable(index, order.target_tile);
        }
        self.clear_planner(index);
        let state = &mut self.units[index].state;
        state.moving = false;
        state.planning = false;
        self.units[index].order = None;
        self.units[index].route.clear();
        self.set_movement_error(index, error);
        let id = self.units[index].state.id;
        self.economy.gatherers.wake_walking(id);
        self.combat.healing.wake(id);
        self.refresh_spacing_order(id);
        self.rest_without_job(index);
    }

    /// An order was dropped. A unit it left "Moving" with no walk to end has
    /// nothing else to tell it that it is free. Returns whether it rests now.
    pub(in crate::game_world) fn rest_if_order_gone(&mut self, id: EntityId) -> bool {
        let Some(&index) = self.lookup.get(&id) else {
            return false;
        };
        let unit = &self.units[index];
        if unit.state.task != crate::UnitTask::Moving
            || unit.state.planning
            || unit.order.is_some()
            || unit.formation.is_some()
        {
            return false;
        }
        self.stop_movement(index);
        self.rest_without_job(index);
        true
    }

    /// Gives a unit whose walk is over and that has no job the task of one
    /// that stands idle, so that its Steward finds it.
    fn rest_without_job(&mut self, index: usize) {
        let id = self.units[index].state.id;
        if !self.economy.gatherers.contains_key(&id)
            && self.hunting_target(id).is_none()
            && !self.combat.attackers.contains_key(&id)
            && !self.economy.builders.contains_key(&id)
        {
            let unit = &mut self.units[index].state;
            unit.task = if unit.carried.is_some() {
                crate::UnitTask::Carrying
            } else {
                crate::UnitTask::Idle
            };
        }
    }
}
