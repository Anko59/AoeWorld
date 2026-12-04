//! Every waiting unit gets an answer. A live 100-player match froze for hours
//! behind near searches that never settled: orders into sealed ground flooded
//! a continent at the fair share's trickle, and any building placed on the
//! flood restarted them, so the planner's own work limit was never reached.
//! They held their player's two slots while everyone behind them was refused.
//! Two bounds, both deterministic, now end such an order the way any failed
//! search ends: the order is dropped and the unit goes idle or back to its
//! job. Neither depends on the planner's work surviving a restart.
use super::{GameWorld, far_planner, far_route};
use crate::GameWorldError;
use aoe_core::{EntityId, PlayerId, TileCoord};
use aoe_map::RoutePlanner;

/// Work a near route may spend while other units queue for its slot. An
/// ordinary detour commits its first leg by `ROUTE_LEG_COMMIT_WORK`; a route of
/// at most `NEAR_ROUTE_TILES` that has spent three times that is most likely
/// searching ground it cannot enter. With no queue it searches on (a forest's
/// one distant gap is worth it) until `NEAR_ROUTE_ANSWER_TICKS`.
pub(crate) const MAX_NEAR_ROUTE_WORK: u32 = 3 * aoe_map::ROUTE_LEG_COMMIT_WORK;
/// Ticks a near order may wait for its route: one minute at 20 Hz.
pub(crate) const NEAR_ROUTE_ANSWER_TICKS: u64 = 1_200;
/// Ticks a far order may wait for its next leg: three minutes at 20 Hz.
pub(crate) const FAR_ROUTE_ANSWER_TICKS: u64 = 3_600;
/// Times a formation's far wait is renewed before the group is ended. In a
/// 99-AI match every far group order of the probe was ended whole at 3,600
/// ticks while its route was still being searched or queued for a slot; a
/// group is many units and the owner's order, so it waits longer. The bound
/// stays: an order into sealed ground (the reason for the deadline) is still
/// answered, by the planner's own proof or after `1 + MAX` waits. A near
/// group's wait is renewed only while its search has spent under
/// `MAX_NEAR_ROUTE_WORK`: it waited for a slot rather than searched.
pub(crate) const MAX_GROUP_ROUTE_RENEWALS: u8 = 4;

/// Renewal and exhaustion use the same definition of a lightly searched route.
fn has_near_route_work_remaining(planner: &RoutePlanner) -> bool {
    planner.work() < MAX_NEAR_ROUTE_WORK
}

impl GameWorld {
    /// True when the waiting unit's route uses its player's far slots.
    pub(super) fn waits_for_far_route(&self, index: usize) -> bool {
        let unit = &self.units[index];
        unit.planner.as_deref().map_or_else(
            || {
                unit.order
                    .is_some_and(|order| far_route(order.waypoint.tile_floor(), order.target_tile))
            },
            far_planner,
        )
    }

    /// True when the waiting unit has used up its time for an answer.
    pub(super) fn route_wait_expired(&self, index: usize) -> bool {
        let limit = if self.waits_for_far_route(index) {
            FAR_ROUTE_ANSWER_TICKS
        } else {
            NEAR_ROUTE_ANSWER_TICKS
        };
        self.tick.0.saturating_sub(self.units[index].planning_since) >= self.config.ticks(limit)
    }

    /// Ends the order of each unit in `ids`, whose wait has expired.
    pub(super) fn expire_route_waits(&mut self, ids: &[EntityId], changed: &mut Vec<EntityId>) {
        for &id in ids {
            let Some(&index) = self.lookup.get(&id) else {
                continue;
            };
            let far = self.waits_for_far_route(index);
            // A lone worker walking to its job waits on the same rule as a
            // formation's carrier; its job survives the wait.
            let worker =
                self.economy.gatherers.contains_key(&id) || self.economy.builders.contains_key(&id);
            let unit = &mut self.units[index];
            // A near carrier that searched little only queued for a slot: in
            // a 100-AI probe 35 group orders, nearly all near, ended so after
            // one minute. One that searched its bound (sealed ground) ends.
            let queued = unit
                .planner
                .as_deref()
                .is_none_or(has_near_route_work_remaining);
            if (far || queued)
                && (unit.formation == Some(id) || worker)
                && unit.route_renewals < MAX_GROUP_ROUTE_RENEWALS
            {
                // The carrier keeps its order and any search it holds.
                unit.route_renewals += 1;
                unit.planning_since = self.tick.0;
                self.route_metrics.attribution.group_wait_renewals += 1;
                continue;
            }
            self.route_metrics.expired += 1;
            self.attribute_expiry(index, id);
            // Only a unit that searched has learned anything about this
            // target; one that never got a slot may ask again at once.
            let searched = self.units[index].planner.is_some();
            self.end_waiting_route(index, id, searched, changed);
        }
    }

    /// Answer a disconnected land search from regions, independently of
    /// work already spent or the fair share available this tick.
    /// True when `to` is cut off from `from` only as a pocket: the nearest
    /// tile `player` reaches is next to it, so refinement serves the order.
    pub(crate) fn pocket_beside_frontier(
        &self,
        player: PlayerId,
        bucket: aoe_map::LandBucket,
        from: TileCoord,
        to: TileCoord,
    ) -> bool {
        self.land_frontier(player, bucket, from, to)
            .ok()
            .flatten()
            .is_some_and(|near| (near.x - to.x).abs().max((near.y - to.y).abs()) <= 1)
    }

    /// Whether the region layer proves `planner`'s near route disconnected;
    /// a proven connection is recorded on the planner.
    pub(super) fn near_route_disconnected(
        &self,
        player: PlayerId,
        bucket: aoe_map::LandBucket,
        planner: &mut aoe_map::RoutePlanner,
    ) -> bool {
        self.near_route_region(player, bucket, planner) == Some(true)
    }

    /// As `near_route_disconnected`, `None` when the bounded query cannot say.
    fn near_route_region(
        &self,
        player: PlayerId,
        bucket: aoe_map::LandBucket,
        planner: &mut aoe_map::RoutePlanner,
    ) -> Option<bool> {
        let from = planner.origin();
        // Endpoint refinement may have replaced an isolated requested tile.
        let to = planner
            .certified_destination()
            .unwrap_or(planner.destination());
        // Bounded: an unbounded query floods the whole reachable continent
        // before it can say no (5.7 ms a refused farm on the 5x replay, 87G
        // instructions in one tick). Unknown is left to the search.
        match self.land_reachable_bounded(player, bucket, from, to) {
            Ok(reach) if reach.is_reachable() => {
                planner.confirm_reachable_destination(from, to);
                Some(false)
            }
            Ok(aoe_map::RegionReachability::Unknown) | Err(_) => None,
            // A requested tile in a pocket beside a mine or a wall is still
            // served from next to it, once refinement certifies that tile.
            Ok(_) => Some(
                planner.certified_destination().is_some()
                    || !self.pocket_beside_frontier(player, bucket, from, to),
            ),
        }
    }

    pub(super) fn end_disconnected_near_route(
        &mut self,
        id: EntityId,
        far: bool,
        changed: &mut Vec<EntityId>,
    ) {
        let Some(&index) = self.lookup.get(&id) else {
            return;
        };
        let unit = &self.units[index];
        if far || unit.state.kind.is_naval() || !self.waiting_for_route(index) {
            return;
        }
        let Some(bucket) = aoe_map::LandBucket::for_radius(unit.state.kind.collision_radius())
        else {
            return;
        };
        let player = unit.state.player;
        // Borrowed in place: the planner stays counted as this unit's.
        let Some(mut planner) = self.units[index].planner.take() else {
            return;
        };
        // Every 40 reference ticks (2 s), and when the endpoints change
        // (#978: asked every tick for every waiting near unit, this was 125M
        // of 352M route-serving instructions a tick on R1).
        let to = planner
            .certified_destination()
            .unwrap_or(planner.destination());
        let period = self.config.ticks(40);
        if !planner.take_region_question(planner.origin(), to, self.tick.0, period) {
            self.units[index].planner = Some(planner);
            return;
        }
        let answer = self.near_route_region(player, bucket, &mut planner);
        let disconnected = answer == Some(true);
        self.units[index].planner = Some(planner);
        if !disconnected {
            return;
        }
        let unit = &self.units[index];
        let Some(planner) = unit.planner.as_deref() else {
            return;
        };
        let work = planner.work();
        let (kind, sample) = (unit.state.kind, planner.clone());
        self.route_metrics.stuck += 1;
        self.route_metrics.sample("stuck", kind, &sample);
        self.route_metrics.failed(work);
        let (from, to) = (sample.origin(), sample.destination());
        let unit = &self.units[index];
        self.route_metrics.attribution.failed(
            kind,
            from,
            to,
            work,
            0,
            unit.route_caller,
            unit.route_issuer,
        );
        if self.units[index].formation == Some(id) {
            let nearest = self
                .land_frontier(self.units[index].state.player, bucket, from, to)
                .ok()
                .flatten();
            self.group_route_failed(
                index,
                Some(GameWorldError::Unreachable),
                0,
                nearest,
                changed,
            );
        } else {
            self.stop_route(index, Some(GameWorldError::Unreachable));
            self.active_movers.remove(id);
            changed.push(id);
        }
    }

    /// Diagnostics: who the wait bound ended (a formation's carrier ends
    /// its whole group).
    fn attribute_expiry(&mut self, index: usize, id: EntityId) {
        let unit = &self.units[index];
        let (kind, held) = (unit.state.kind, unit.planner.is_some());
        let ends = unit
            .order
            .map(|order| (order.waypoint.tile_floor(), order.target_tile));
        let members = (unit.formation == Some(id)).then(|| self.group_size(id).unwrap_or(1));
        let attribution = &mut self.route_metrics.attribution;
        if let Some((from, to)) = ends {
            attribution.expired(kind, from, to);
        }
        attribution.expired_without_planner += u64::from(!held);
        match members {
            Some(count) => {
                attribution.group_orders_expired += 1;
                attribution.group_members_expired += count as u64;
            }
            None => attribution.single_expired += 1,
        }
    }

    /// Gives up on a waiting unit's route: not proven unreachable, but out of
    /// its bound. With `remember` a re-sent order from the same tile is
    /// refused for a while rather than taking a slot again at the queue's back.
    pub(crate) fn end_waiting_route(
        &mut self,
        index: usize,
        id: EntityId,
        remember: bool,
        changed: &mut Vec<EntityId>,
    ) {
        if remember && let Some(order) = self.units[index].order {
            self.remember_unreachable(index, order.target_tile);
        }
        let group = self.end_group_of(index);
        self.stop_route(index, Some(GameWorldError::PathBudgetExceeded));
        self.fail_group_members(&group);
        self.active_movers.remove(id);
        changed.push(id);
    }

    /// A formation's carrier owns the group's only route, so its failure is
    /// the group's. Removes the group and returns the members besides the
    /// carrier, which the caller stops once the carrier is stopped.
    fn end_group_of(&mut self, index: usize) -> Vec<EntityId> {
        let id = self.units[index].state.id;
        // A detached member's own detour is its own: rejoin handles its end.
        let Some(leader) = self.units[index].formation.filter(|&leader| leader == id) else {
            return Vec::new();
        };
        let mut ids = self.dissolve_group(leader);
        if !ids.contains(&id) {
            ids.push(id);
        }
        for &member in &ids {
            if let Some(&at) = self.lookup.get(&member) {
                self.units[at].formation = None;
            }
        }
        // A General's squad must not stay marked as routed: its next decision
        // orders the march again (bounded by the unreachable memory).
        for &member in &ids {
            let general = self.general_controller(member).unwrap_or(member);
            if let Some(army) = self.economy.generals.armies.get_mut(&general) {
                army.routed = None;
            }
        }
        ids.retain(|&member| member != id);
        ids
    }

    fn fail_group_members(&mut self, members: &[EntityId]) {
        for &member in members {
            let Some(&at) = self.lookup.get(&member) else {
                continue;
            };
            self.stop_member(at);
            self.set_movement_error(at, Some(GameWorldError::PathBudgetExceeded));
        }
    }
}
