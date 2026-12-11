//! Retained planning ahead shares the unused fair-pass work allowance.
use crate::game_world::parallel::par_each_mut;
use crate::game_world::route_scheduler::{LookaheadWork, REGION_PROOF_STEP, ROUTE_SLICE_WORK};
use crate::{GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId};
use aoe_map::RoutePlanner;

/// One walking unit's planning ahead, polled on a worker.
struct Ahead {
    index: usize,
    planner: RoutePlanner,
    kind: UnitKind,
    player: PlayerId,
    share: u32,
    work: Option<Box<LookaheadWork>>,
    /// Work spent on legs that started inside a live guide, and the steps of
    /// the shadow descents down those guides (counted, never walked).
    covered_work: u32,
    descent_steps: u32,
    /// The leg start last priced, and whether a guide answers it.
    priced: Option<aoe_core::TileCoord>,
    guided: bool,
}

impl GameWorld {
    /// Plans the leg after the one each moving unit is walking, from what
    /// the waiting units left of the tick budget, so a walking unit does not
    /// pause between legs. A search that fails here is reported when the unit
    /// has used the segments already planned. Each unit's share is fixed
    /// before the searches run on workers (#978: serial, they were 432M of
    /// 2,375M main-thread instructions a tick on the 5x save).
    #[inline(never)] // a symbol of its own for the Callgrind stage counters
    pub(crate) fn plan_routes_ahead(&mut self, movers: &[EntityId], start: usize, budget: u32) {
        self.passes
            .record(crate::game_world::Pass::LookaheadScan, movers.len());
        let wanting = (0..movers.len())
            .map(|turn| movers[(start + turn) % movers.len()])
            .filter_map(|id| self.lookup.get(&id).copied())
            .filter(|&index| {
                self.units[index].order.is_some()
                    && !self.villager_route_stops(index)
                    && self.units[index]
                        .planner
                        .as_deref()
                        .is_some_and(RoutePlanner::wants_lookahead)
            })
            .collect::<Vec<_>>();
        if wanting.is_empty() || budget == 0 {
            return;
        }
        // At least one work each, for at most `budget` units.
        let share = (budget / wanting.len() as u32).clamp(1, ROUTE_SLICE_WORK);
        let mut searches = Vec::new();
        for &index in wanting.iter().take(budget as usize) {
            if let Some(planner) = self.take_planner(index) {
                searches.push(Ahead {
                    index,
                    kind: self.units[index].state.kind,
                    player: self.units[index].state.player,
                    planner,
                    share,
                    work: self.units[index].lookahead_work.take(),
                    covered_work: 0,
                    descent_steps: 0,
                    priced: None,
                    guided: false,
                });
            }
        }
        let before: Vec<_> = searches
            .iter()
            .map(|s| {
                (
                    s.planner.work(),
                    s.planner.certified_destination(),
                    s.planner.planned_leg(),
                )
            })
            .collect();
        let probe = self.planning_probe.clone();
        let span = probe.as_ref().and_then(|p| p.movement_span("plan_ahead"));
        {
            let world = &*self;
            par_each_mut(&mut searches, |search| world.plan_ahead_steps(search));
        }
        drop(span);
        for (search, (work_before, certified_before, leg_before)) in
            searches.into_iter().zip(before)
        {
            let Ahead {
                index,
                planner,
                kind,
                work,
                covered_work,
                descent_steps,
                ..
            } = search;
            self.route_metrics.route_work_lookahead_guided += u64::from(covered_work);
            self.route_metrics.route_guide_descent_steps += u64::from(descent_steps);
            if certified_before.is_none() && planner.certified_destination().is_some() {
                self.route_metrics
                    .sample("certified-nearest", kind, &planner);
            }
            let spent = planner.work().saturating_sub(work_before);
            self.route_metrics.lookahead_work += u64::from(spent);
            self.route_metrics.route_work_lookahead += u64::from(spent);
            self.units[index].lookahead_work = work;
            self.demand_route_work(Some(self.units[index].state.id), 2, spent);
            let (from, to) = (planner.origin(), planner.destination());
            self.route_metrics
                .attribution
                .work(kind, from, to, 2, spent);
            let leg = planner.planned_leg();
            if leg != leg_before {
                self.route_metrics.attribution.caller_found(
                    self.units[index].route_caller,
                    leg.1.saturating_sub(leg_before.1),
                );
            }
            let found = planner.has_route_continuation();
            self.store_planner(index, Some(planner));
            // A carrier still waiting whose leg was found ahead (a kept leg
            // answers at once) walks it now: a parked group wakes, as it
            // does when a served search finds its route.
            if found && self.waiting_for_route(index) {
                self.wake_parked_formation(self.units[index].state.id);
            }
        }
    }

    /// Spends what is left of `search`'s share, answering region proofs
    /// between steps of `REGION_PROOF_STEP`.
    fn plan_ahead_steps(&self, search: &mut Ahead) {
        let (kind, player) = (search.kind, search.player);
        loop {
            self.reuse_region_endpoint_proof(&mut search.planner, kind, player);
            let step = search.share.min(REGION_PROOF_STEP);
            let before = search.planner.work();
            let leg_before = search.planner.planned_leg();
            // A leg that starts inside a live guide: walk its descent in a
            // shadow (counted, then discarded), once per leg.
            if search.priced != Some(leg_before.0) {
                search.priced = Some(leg_before.0);
                search.guided = self.price_guided_leg(search, leg_before.0);
            }
            self.plan_world_route_ahead(&mut search.planner, step, kind, player);
            let spent = search.planner.work().saturating_sub(before);
            if search.guided {
                search.covered_work += spent;
            }
            if spent != 0 {
                search
                    .work
                    .get_or_insert_with(Default::default)
                    .spend(spent);
            }
            let leg = search.planner.planned_leg();
            if leg != leg_before
                && let Some(work) = &mut search.work
            {
                work.commit(leg.0);
            }
            search.share -= spent.min(search.share);
            // Short of its step, the planner stopped by itself.
            if spent < step || search.share == 0 {
                break;
            }
        }
        self.reuse_region_endpoint_proof(&mut search.planner, kind, player);
    }

    /// Walks the shadow descent of a leg starting at `from` under its own
    /// span and books its steps. True when a guide answers the leg: the
    /// descent has at least one step.
    fn price_guided_leg(&self, search: &mut Ahead, from: aoe_core::TileCoord) -> bool {
        let player = search.player;
        let Some((goal, guide)) =
            self.route_guides
                .covering(player, search.planner.destination(), from)
        else {
            return false;
        };
        let _span = self
            .planning_probe
            .as_ref()
            .and_then(|p| p.movement_span("ahead_descent"));
        match self.guide_descent(guide, player, from, goal) {
            Some(tiles) if tiles.len() > 1 => {
                search.descent_steps += (tiles.len() - 1) as u32;
                true
            }
            _ => false,
        }
    }
}
