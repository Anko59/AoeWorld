//! Leg-wise search. One exact sparse A* runs from the end of the planned route
//! toward the destination and is committed as soon as it has proven a leg:
//! the destination, a tile `ROUTE_LEG_PROGRESS_TILES` nearer, or, once
//! `ROUTE_LEG_COMMIT_WORK` is spent, the nearest tile closed so far. Every leg
//! ends strictly nearer the destination than it starts, so legs cannot cycle,
//! and the frontier of a finished leg is dropped before the next one starts.
use super::RoutePlannerPoll;
use super::reconstruction::ReconstructionState;
use super::search::{self, ActiveExpansion, SearchState};
use super::{
    MAX_ROUTE_PLANNER_NODES, ROUTE_LEG_COMMIT_WORK, ROUTE_LEG_PROGRESS_TILES, RoutePlanner,
    RouteTerrain, Terminal, heuristic,
};
use crate::{EnvironmentPageError, Path, ResourceOverlay};
use aoe_core::TileCoord;

/// The next leg is planned ahead only while fewer planned steps than this wait
/// to be emitted: enough to hide the search behind the walk, small enough that
/// a redirected order wastes little work and retains a short route.
const LOOKAHEAD_STEPS: usize = 64;
const LEG_PROGRESS_COST: u64 =
    ROUTE_LEG_PROGRESS_TILES as u64 * super::super::ORTHOGONAL_COST as u64;

impl RoutePlanner {
    /// When only unissued steps can be invalidated, a subscriber needs to
    /// ask only about closures inside this box. A proof or frontier needs
    /// the ordinary checks on all openings and closures.
    pub fn planned_steps_area(&self) -> Option<aoe_core::TileRect> {
        if self.pocket.is_some()
            || self.resolution.is_some()
            || self.search.is_some()
            || self.reconstruction.is_some()
            || (self.marching && self.resolved_destination.is_some())
        {
            return None;
        }
        // Even a diagonal advances at most one tile along either axis.
        // A march checks the two corners beside the route as well.
        let len = self.route_directions.as_ref().map_or(0, Vec::len);
        let reach = (len - self.route_cursor) as i32 + i32::from(self.marching);
        let at = self.route_position;
        Some(aoe_core::TileRect::new(
            TileCoord::new(at.x.saturating_sub(reach), at.y.saturating_sub(reach)),
            TileCoord::new(
                at.x.saturating_add(reach + 1),
                at.y.saturating_add(reach + 1),
            ),
        ))
    }

    pub(super) fn emit_segment(&mut self) -> RoutePlannerPoll {
        let Some(directions) = self.route_directions.as_ref() else {
            return RoutePlannerPoll::Pending;
        };
        if self.route_cursor >= directions.len() {
            self.terminal.get_or_insert(Terminal::Complete);
            return RoutePlannerPoll::Complete;
        }
        let end = self
            .route_cursor
            .saturating_add(super::MAX_SEGMENT_STEPS)
            .min(directions.len());
        let mut tiles = Vec::with_capacity(end - self.route_cursor + 1);
        tiles.push(self.route_position);
        let mut cost = 0_u64;
        for (index, direction) in directions
            .iter()
            .enumerate()
            .take(end)
            .skip(self.route_cursor)
        {
            let (dx, dy) = search::neighbor_offset(*direction);
            self.route_position =
                TileCoord::new(self.route_position.x + dx, self.route_position.y + dy);
            tiles.push(self.route_position);
            cost = cost.saturating_add(u64::from(self.route_costs[index]));
        }
        self.route_cursor = end;
        if self.route_cursor == directions.len() && self.leg_origin == self.effective_destination()
        {
            self.terminal
                .get_or_insert(if self.resolved_destination.is_some() {
                    Terminal::Unreachable
                } else {
                    Terminal::Complete
                });
        }
        RoutePlannerPoll::Path(Path { tiles, cost })
    }

    /// True once the planned route ends at the destination.
    pub(super) fn route_is_complete(&self) -> bool {
        self.route_directions.is_some() && self.leg_origin == self.effective_destination()
    }

    /// True while a later leg can usefully be searched before the unit has
    /// used up the segments already planned.
    pub fn wants_lookahead(&self) -> bool {
        self.terminal.is_none()
            && !self.route_is_complete()
            && (self.resolution.is_some()
                || self.hierarchy.is_some()
                || self.needs_local_lookahead())
    }

    pub(super) fn needs_local_lookahead(&self) -> bool {
        self.route_directions
            .as_ref()
            .is_some_and(|route| route.len().saturating_sub(self.route_cursor) <= LOOKAHEAD_STEPS)
    }

    /// Spends `budget` on the next leg without emitting a segment, so a moving
    /// unit does not stop at the end of its current leg. A failed search is
    /// reported by `poll` after the segments already planned.
    pub fn plan_ahead(
        &mut self,
        terrain: &dyn RouteTerrain,
        overlay: &ResourceOverlay,
        budget: u32,
        cancelled: &dyn Fn() -> bool,
    ) {
        if budget == 0 || !self.wants_lookahead() {
            return;
        }
        let result = if cancelled() {
            Err(Terminal::Environment(EnvironmentPageError::Cancelled))
        } else {
            self.search_leg(terrain, overlay, budget, cancelled)
        };
        if let Err(terminal) = result {
            self.finish_terminal(terminal);
        }
    }

    fn charge(&mut self, remaining: &mut u32) {
        self.work = self.work.saturating_add(1);
        self.leg_work = self.leg_work.saturating_add(1);
        *remaining -= 1;
    }

    pub(super) fn begin_reconstruction(&mut self, target: TileCoord) -> Result<(), Terminal> {
        if self.retained_entries().saturating_add(1) > MAX_ROUTE_PLANNER_NODES {
            return Err(Terminal::SearchLimit);
        }
        self.reconstruction = Some(ReconstructionState::new(target));
        self.update_peak_retained_entries();
        Ok(())
    }

    /// Advances the current leg by at most `budget` work units and returns
    /// when the budget is spent or the leg has joined the planned route.
    pub(super) fn search_leg(
        &mut self,
        terrain: &dyn RouteTerrain,
        overlay: &ResourceOverlay,
        budget: u32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), Terminal> {
        let _span = terrain
            .route_generator()
            .and_then(|generator| generator.measure_navigation(crate::NavigationPhase::Search));
        if let Some(graph) = terrain.march_graph() {
            return self.march(graph, terrain, overlay, budget, cancelled);
        }
        if !terrain.memoize_route_queries() {
            return self.search_leg_with(terrain, overlay, budget, cancelled);
        }
        let memo = super::memo::MemoTerrain::new(terrain, overlay);
        self.search_leg_with(&memo, overlay, budget, cancelled)
    }

    fn search_leg_with(
        &mut self,
        terrain: &dyn RouteTerrain,
        overlay: &ResourceOverlay,
        budget: u32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), Terminal> {
        let mut remaining = if self.reconstruction.is_some() {
            budget
        } else {
            self.guide(terrain, overlay, budget, cancelled)?
        };
        while remaining > 0 {
            if self.reconstruction.is_some() {
                let previous_work = self.work;
                self.advance_reconstruction(cancelled, terrain.route_generator().is_some())?;
                if self.work > previous_work {
                    remaining -= 1;
                }
                if self.reconstruction.is_none() {
                    self.keep_shared_leg(terrain, overlay);
                    return Ok(());
                }
                continue;
            }
            if self.needs_guidance(terrain, overlay) {
                remaining = self.guide(terrain, overlay, remaining, cancelled)?;
                if remaining == 0 {
                    return Ok(());
                }
                if self.reconstruction.is_some() {
                    continue;
                }
            }
            if self.leg_work >= self.max_work {
                if self.resolution.is_some() {
                    return Ok(());
                }
                // Out of work: the best partial route, when one exists.
                let Some((best, _)) = self.leg_best else {
                    return Err(Terminal::SearchLimit);
                };
                self.begin_reconstruction(best)?;
                continue;
            }
            if self.validation_step < 2 {
                let tile = if self.validation_step == 0 {
                    self.origin
                } else {
                    self.effective_destination()
                };
                self.charge(&mut remaining);
                self.validation_step += 1;
                if !search::checked_walkable(terrain, overlay, tile, cancelled)? {
                    return Err(Terminal::InvalidDestination);
                }
                continue;
            }
            if !self.pocket_checked
                && self.resolution.is_none()
                && self.leg_work >= super::POCKET_CHECK_WORK
            {
                if !self.check_destination_pocket(terrain, overlay, &mut remaining, cancelled)? {
                    return Ok(());
                }
                if self.resolution.is_some() {
                    remaining = self.guide(terrain, overlay, remaining, cancelled)?;
                }
                continue;
            }
            // The commit work ends a leg only at a tile nearer its target. With
            // none found, a turn that is closed off would cost a whole flood.
            if self.leg_work >= ROUTE_LEG_COMMIT_WORK
                && self.leg_best.is_none()
                && self.leaves_course(terrain)
            {
                continue;
            }
            if self.search.is_none() && self.answer_shared_leg(terrain, overlay)? {
                return Ok(());
            }
            let target = self.leg_target();
            let search = self
                .search
                .get_or_insert_with(|| SearchState::new(self.leg_origin, target));
            if let Some(active) = search.active {
                if active.next_neighbor == 8 {
                    search.active = None;
                    self.expansions = self.expansions.saturating_add(1);
                } else {
                    self.expand_tile(active, terrain, overlay, &mut remaining, cancelled)?;
                }
                continue;
            }

            let Some(current) = search.open.pop_first() else {
                if self.leaves_course(terrain) {
                    continue;
                }
                if !self.guidance_checked && self.provisional_map_leg(terrain) {
                    self.begin_guidance(terrain, overlay, cancelled)?;
                    return Ok(());
                }
                if self.resolution.is_some() || self.hierarchy.is_some() {
                    return Ok(());
                }
                self.nearest_reached = Some(self.leg_best.map_or(self.leg_origin, |(t, _)| t));
                return Err(Terminal::Unreachable);
            };
            let record = search.records.get(&current.tile);
            self.charge(&mut remaining);
            let Some(record) = record else {
                continue;
            };
            if current.cost != super::super::priority_cost(record.cost()) {
                continue;
            }
            self.include_bounds(current.tile);
            if let Some(target) = self.leg_end(current.tile) {
                self.note_shared_leg_end(terrain);
                self.begin_reconstruction(target)?;
                continue;
            }
            if let Some(search) = self.search.as_mut() {
                search.active = Some(ActiveExpansion {
                    tile: current.tile,
                    cost: record.cost(),
                    next_neighbor: 0,
                });
            }
            self.update_peak_retained_entries();
        }
        Ok(())
    }

    /// The target, proof and non-search storage stay fixed while probing a
    /// tile. Return to the planner exactly where a proof or guidance may
    /// start, even in the middle of the eight neighbours.
    fn expand_tile(
        &mut self,
        mut active: ActiveExpansion,
        terrain: &dyn RouteTerrain,
        overlay: &ResourceOverlay,
        remaining: &mut u32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), Terminal> {
        let mut stop = self.max_work;
        for boundary in [
            super::POCKET_CHECK_WORK,
            super::guidance::GUIDANCE_AFTER_WORK,
        ] {
            if self.leg_work < boundary {
                stop = stop.min(boundary);
            }
        }
        let count = (*remaining)
            .min(stop - self.leg_work)
            .min(u32::from(8 - active.next_neighbor));
        let outside = self.entries_outside_search();
        let proof = self
            .resolution
            .as_ref()
            .map(|resolution| resolution.overlay())
            .or_else(|| self.provisional_map_leg(terrain).then_some(overlay));
        let context = search::ExpansionContext::new(self.leg_target(), terrain, overlay, cancelled)
            .with_proof_overlay(proof);
        let search = self.search.as_mut().ok_or(Terminal::SearchLimit)?;
        for _ in 0..count {
            let offset = search::neighbor_offset(active.next_neighbor);
            active.next_neighbor += 1;
            self.work = self.work.saturating_add(1);
            self.leg_work += 1;
            *remaining -= 1;
            context.expand_neighbor(search, active, offset)?;
            let retained = outside.saturating_add(search.retained_entries());
            self.peak_retained_entries = self.peak_retained_entries.max(retained);
            if retained > MAX_ROUTE_PLANNER_NODES {
                return Err(Terminal::SearchLimit);
            }
        }
        // An exhausted poll leaves even neighbour 8 pending until the next
        // poll accounts for the completed expansion.
        search.active = Some(active);
        Ok(())
    }

    /// Decides, for a tile the search has just closed, where this leg ends.
    /// Closed tiles carry their final cost, so the route to them is exact.
    fn leg_end(&mut self, closed: TileCoord) -> Option<TileCoord> {
        if closed == self.leg_target() {
            return Some(closed);
        }
        let from_origin = heuristic(self.leg_origin, self.leg_target());
        let remaining = heuristic(closed, self.leg_target());
        if remaining < self.leg_best.map_or(from_origin, |(_, best)| best) {
            self.leg_best = Some((closed, remaining));
        }
        // Nearer by the straight line proves nothing while the portal route
        // is still being found: the tile can be the end of a bay, and the
        // unit then walks in and back out (#1936, a leg 6,188 work deep ended
        // 51 tiles into a dead end, the route 1.7 times the cheapest). The
        // search goes on; the guidance, or the commit work, ends the leg.
        let guidance_pending = self.hierarchy.is_some() || self.resolution.is_some();
        if !guidance_pending && remaining.saturating_add(LEG_PROGRESS_COST) <= from_origin {
            return Some(closed);
        }
        if self.leg_work >= ROUTE_LEG_COMMIT_WORK {
            return self.leg_best.map(|(best, _)| best);
        }
        None
    }
}

#[path = "legs/tests.rs"]
#[cfg(test)]
mod tests;
