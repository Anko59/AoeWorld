//! Work positions reserve circles around the resource footprint, not whole tiles.
use super::*;
use crate::game_world::movement_step::{settling::PASS_AFTER_TICKS, slots::squared};
use aoe_core::FIXED_SUBUNITS_PER_TILE;
use aoe_map::RegionReachability;
use std::collections::BTreeMap;

impl GameWorld {
    pub(crate) fn crowded_resource_approach(&self, id: EntityId) -> bool {
        self.economy.gatherers.get(&id).is_some_and(|task| {
            task.farm.is_none()
                && task.animal.is_none()
                && task.fish.is_none()
                && (task.crowded
                    || self
                        .economy
                        .gatherers
                        .count_target(super::WorkTarget::Node(task.node))
                        >= 11)
        })
    }

    pub(super) fn blocked_at_worksite(&self, id: EntityId, tile: TileCoord) -> bool {
        self.lookup.get(&id).is_some_and(|&index| {
            let worker = &self.units[index];
            worker
                .obstruction
                .is_some_and(|o| o.blocked >= PASS_AFTER_TICKS)
                && near_worksite(worker.state.position.tile_floor(), tile)
        })
    }

    pub(crate) fn constrained_worksite(&self, kind: UnitKind, tile: TileCoord) -> bool {
        self.static_work_positions(kind, tile).constrained
    }

    pub(super) fn refine_gather_approach(&mut self, id: EntityId) {
        if !(self.tick.0 + u64::from(id.0)).is_multiple_of(u64::from(self.config.tick_hz)) {
            return;
        }
        let refine = self.economy.gatherers.get(&id).is_some_and(|task| {
            task.phase == GatherPhase::Approaching
                && self.tick.0 >= task.retry_tick
                && task.crowded
                && task.farm.is_none()
                && task.animal.is_none()
                && task.fish.is_none()
                && task.work_position.is_some_and(|at| {
                    self.unit(id).is_some_and(|u| {
                        u.position.tile_floor().x.abs_diff(task.tile.x) <= 8
                            && u.position.tile_floor().y.abs_diff(task.tile.y) <= 8
                            && squared(u.position, at) > 768 * 768
                            && self.constrained_worksite(u.kind, task.tile)
                            && !self.interaction_line_clear(u.kind, u.position, at)
                    })
                })
        });
        if refine {
            let _span = self.part_span("gather_refine");
            self.repick_obstructed_gatherer(id);
        }
    }

    pub(super) fn wait_for_gather_approach(&self, task: &mut GatherTask) {
        task.phase = GatherPhase::WaitingApproach;
        task.work_position = None;
        // Give a newly blocked worker the next tick to take an open spot.
        // Repeated interruptions pause for 1, 2, 4, then 8 seconds.
        let delay = if task.approach_backoff == 0 {
            1
        } else {
            u64::from(self.config.tick_hz) << (task.approach_backoff - 1)
        };
        task.retry_tick = self.tick.0 + delay;
        task.approach_backoff = (task.approach_backoff + 1).min(4);
    }

    pub(super) fn retry_gather_approach(&mut self, index: usize, task: &mut GatherTask) -> bool {
        if self.tick.0 < task.retry_tick {
            return true;
        }
        let id = self.units[index].state.id;
        if let Some(farm) = task.farm {
            if self.farm_remaining(farm).is_none_or(|food| food == 0) {
                return self.resume_resource(id, task);
            }
        } else if self.resource_remaining(task.node) == Some(0) {
            return self.resume_resource(id, task);
        }
        match self.approach_resource(id, task.tile) {
            Ok(()) => {
                task.phase = GatherPhase::Approaching;
                task.retry_tick = 0;
                task.work_position = self.movement_order(id).map(|order| order.destination);
                true
            }
            Err(EconomyError::Movement(GameWorldError::Unreachable))
                if self.walking_resource_refused(id, task.tile) =>
            {
                self.set_movement_error(index, Some(GameWorldError::Unreachable));
                task.phase = GatherPhase::Approaching;
                self.failed_gather_approach(index, task)
            }
            Err(EconomyError::Movement(GameWorldError::Unreachable))
                if task.farm.is_none()
                    && near_worksite(self.units[index].state.position.tile_floor(), task.tile)
                    && self.replacement_resource(id, task) =>
            {
                true
            }
            Err(_) => {
                self.wait_for_gather_approach(task);
                true
            }
        }
    }

    pub(super) fn admit_resource_approach(&mut self, id: EntityId, task: &mut GatherTask) -> bool {
        (self.known_work_slot(task.node, task.kind, id)
            && (self.approach_resource(id, task.tile).is_ok()
                || self.queue_resource_approach(id, task.tile)))
            || self.replacement_initial_resource(id, task)
    }

    /// Nearby friendly traffic can clear; an isolated static failure ends the job.
    pub(super) fn gather_traffic_blocked(&self, id: EntityId) -> bool {
        let Some(&index) = self.lookup.get(&id) else {
            return false;
        };
        self.friendly_contact_pressure(index, 2)
    }

    /// Reserved work points are preferences. Physical contact and full body
    /// clearance, rather than another worker's future point, decide arrival.
    pub(super) fn gather_contact(&self, index: usize, task: &GatherTask) -> bool {
        let unit = self.units[index].state;
        self.gather_contact_geometry(index, task)
            && self.body_position_clear(unit.kind, unit.position)
            && self.work_contact_clear(index)
    }

    pub(super) fn gather_contact_geometry(&self, index: usize, task: &GatherTask) -> bool {
        let unit = self.units[index].state;
        if task.phase != GatherPhase::Approaching
            || unit.kind != UnitKind::Villager
            || task.animal.is_some()
        {
            return false;
        }
        if let Some(farm) = task.farm {
            // Keep the whole body on this walkable field, so stopping early
            // cannot obstruct a neighboring plot's entrance.
            let field = self.farm_work_tiles(farm, task.tile);
            let scale = i64::from(FIXED_SUBUNITS_PER_TILE);
            let radius = i64::from(unit.kind.collision_radius());
            let (x, y) = (i64::from(unit.position.x), i64::from(unit.position.y));
            x - radius >= i64::from(field.min.x) * scale
                && x + radius <= i64::from(field.max.x) * scale
                && y - radius >= i64::from(field.min.y) * scale
                && y + radius <= i64::from(field.max.y) * scale
        } else {
            self.at_work_position(unit.id, task.tile)
        }
    }

    pub(crate) fn resource_has_work_spot(&self, id: EntityId, target: TileCoord) -> bool {
        !self.resource_work_positions(id, target).is_empty()
    }

    /// A resource's tile is often blocked. Certify a contact point from the
    /// worker's current position, ignoring traffic that can clear on arrival.
    /// For a choice among sites: one that is only reached by a long way round
    /// is passed over.
    pub(crate) fn walking_resource_reachable(&self, id: EntityId, target: TileCoord) -> bool {
        self.walking_resource_reachable_in(id, target, |_| true)
    }

    /// For the site a worker was sent to: no walk leads there. A long way
    /// round is no refusal, its route is proved in slices as it is walked.
    pub(crate) fn walking_resource_refused(&self, id: EntityId, target: TileCoord) -> bool {
        self.resource_way(id, target, |_| true) == RegionReachability::Unreachable
    }

    /// For a site taken in place of `site`, where the worker was sent: a long
    /// way round will do only if the way to `site` was one too.
    pub(crate) fn walking_resource_in_place_of(
        &self,
        id: EntityId,
        site: TileCoord,
        target: TileCoord,
    ) -> bool {
        match self.resource_way(id, target, |_| true) {
            RegionReachability::Unknown => {
                self.resource_way(id, site, |_| true) == RegionReachability::Unknown
            }
            way => way.is_reachable(),
        }
    }

    pub(in super::super) fn walking_resource_reachable_in(
        &self,
        id: EntityId,
        target: TileCoord,
        accepts_contact: impl Fn(TileCoord) -> bool,
    ) -> bool {
        self.resource_way(id, target, accepts_contact)
            .is_reachable()
    }

    /// What one short search of the land says about the walk to `target`.
    /// Asked to the end, a single tree over a long way round read a whole
    /// continent within one step (#2434).
    pub(in super::super) fn resource_way(
        &self,
        id: EntityId,
        target: TileCoord,
        accepts_contact: impl Fn(TileCoord) -> bool,
    ) -> RegionReachability {
        let Some(unit) = self.unit(id) else {
            return RegionReachability::Unreachable;
        };
        if unit.kind.is_naval() {
            return RegionReachability::Connected;
        }
        let from = self.route_origin(unit.kind, unit.position).tile_floor();
        if accepts_contact(from)
            && self.at_work_position(id, target)
            && self.interaction_static_clear(unit.kind, unit.position)
        {
            return RegionReachability::Connected;
        }
        let points = self.static_work_positions(unit.kind, target);
        let Some(bucket) = aoe_map::LandBucket::for_radius(unit.kind.collision_radius()) else {
            return RegionReachability::Unreachable;
        };
        let contacts = || {
            points
                .contact_tiles
                .iter()
                .copied()
                .filter(|&tile| accepts_contact(tile))
        };
        self.land_contact_way(unit.player, bucket, from, contacts())
            .unwrap_or_else(|_| self.way_to_any(&unit, from, contacts()))
    }

    /// What one short search of the land says about the walk of a land unit
    /// to any of `contacts`: the first proved way ends it.
    pub(super) fn way_to_any(
        &self,
        unit: &crate::GameUnit,
        from: TileCoord,
        contacts: impl IntoIterator<Item = TileCoord>,
    ) -> RegionReachability {
        use RegionReachability::{Connected, Unknown, Unreachable};
        let Some(bucket) = aoe_map::LandBucket::for_radius(unit.kind.collision_radius()) else {
            return Unreachable;
        };
        let mut way = Unreachable;
        // Contacts on one piece of ground share their answer.
        let mut asked = Vec::new();
        for tile in contacts {
            let Some(ground) = self.land_ground(bucket, tile) else {
                continue;
            };
            if asked.contains(&ground) {
                continue;
            }
            match self.land_reachable_bounded(unit.player, bucket, from, tile) {
                Ok(answer) if answer.is_reachable() => return Connected,
                Ok(Unknown) => way = Unknown,
                _ => {}
            }
            asked.push(ground);
        }
        way
    }

    fn walking_contact_reachable(
        &self,
        unit: crate::GameUnit,
        at: aoe_core::WorldPosition,
        checked: &mut BTreeMap<TileCoord, bool>,
    ) -> bool {
        if unit.kind.is_naval() {
            return true;
        }
        *checked.entry(at.tile_floor()).or_insert_with(|| {
            aoe_map::LandBucket::for_radius(unit.kind.collision_radius()).is_some_and(|bucket| {
                self.land_reachable_bounded(
                    unit.player,
                    bucket,
                    self.route_origin(unit.kind, unit.position).tile_floor(),
                    at.tile_floor(),
                )
                // A failed terrain read leaves the ordinary planner in charge.
                .unwrap_or(RegionReachability::Unknown)
                    != RegionReachability::Unreachable
            })
        })
    }

    /// The closest free work position, the first one an approach tries.
    pub(crate) fn resource_work_spot(
        &self,
        id: EntityId,
        target: TileCoord,
    ) -> Option<aoe_core::WorldPosition> {
        self.ranked_work_spots(id, target)
            .map(|(first, _, _)| first)
    }

    /// Keep the free positions for an immediate move to the chosen resource.
    pub(super) fn ranked_work_spots(
        &self,
        id: EntityId,
        target: TileCoord,
    ) -> Option<(aoe_core::WorldPosition, bool, Vec<aoe_core::WorldPosition>)> {
        let unit = self.unit(id)?;
        let points = self.resource_work_positions(id, target);
        let first = points
            .iter()
            .copied()
            .find(|&at| self.interaction_line_clear(unit.kind, unit.position, at));
        Some((
            first.or_else(|| points.first().copied())?,
            first.is_some(),
            points,
        ))
    }

    pub(super) fn resource_work_positions(
        &self,
        id: EntityId,
        target: TileCoord,
    ) -> Vec<aoe_core::WorldPosition> {
        let Some(unit) = self.unit(id) else {
            return Vec::new();
        };
        self.count_gather(Count::WorkSpots, 1);
        let index = self.lookup[&id];
        if !unit.kind.is_naval()
            && self.at_work_position(id, target)
            && self.interaction_static_clear(unit.kind, unit.position)
            && self.work_point_clear(index, unit.position)
        {
            return vec![unit.position];
        }
        let points = self.static_work_positions(unit.kind, target);
        let mut candidates = points.inner.clone();
        // A worker already in contact need not walk to a canonical candidate.
        if self.at_work_position(id, target)
            && self.interaction_static_clear(unit.kind, unit.position)
        {
            candidates.push(unit.position);
        }
        let free = |at: aoe_core::WorldPosition| {
            !self.destination_point_reserved(at, id) && !self.position_occupied(index, at, true)
        };
        candidates.retain(|&at| free(at));
        if !unit.kind.is_naval() {
            let compressed = self.crowded_resource_approach(id)
                || (candidates.is_empty()
                    && aoe_core::WorldPosition::from_tile_center(target)
                        .ok()
                        .is_some_and(|at| self.friendly_contact_pressure_at(index, at, 11)));
            if candidates.is_empty() || compressed {
                candidates.extend(
                    points
                        .outer
                        .iter()
                        .copied()
                        .filter(|&at| free(at) || (compressed && self.work_point_clear(index, at))),
                );
            }
        }
        // Sort the cheap, total distance key once. Callers inspect direct
        // candidates lazily, preserving the direct-first order without rays
        // inside O(n log n) sort comparisons.
        candidates.sort_unstable_by_key(|&at| (squared(unit.position, at), at.y, at.x));
        candidates
    }

    /// A crowded job may queue at a statically reachable contact point. Unit
    /// reservations cannot reject the order; actual bodies still block steps.
    pub(super) fn queue_resource_approach(&mut self, id: EntityId, target: TileCoord) -> bool {
        let Some(unit) = self.unit(id) else {
            return false;
        };
        let mut points = self.static_work_positions(unit.kind, target).inner.clone();
        points.sort_unstable_by_key(|&at| (squared(unit.position, at), at.y, at.x));
        if !unit.kind.is_naval() {
            let index = self.lookup[&id];
            points.retain(|&at| self.work_queue_point_clear(index, at));
        }
        if self.check_work_contacts(&unit) {
            let mut checked = BTreeMap::new();
            points.retain(|&at| self.walking_contact_reachable(unit, at, &mut checked));
        }
        points
            .into_iter()
            .take(8)
            .any(|at| self.issue_trip_move(id, at).is_ok())
    }

    /// Traffic is temporary. Retry a valid fishing job at most once a second,
    /// retaining its reservation. Like land gathering, give the job up after
    /// `MAX_APPROACH_FAILURES` failed approaches so it cannot wait forever.
    pub(super) fn retry_fishing_approach(&mut self, id: EntityId, task: &mut GatherTask) -> bool {
        let Some(left) = self.resource_remaining(task.node) else {
            return false;
        };
        if left == 0 {
            return self.resume_resource(id, task);
        }
        if self.tick.0 < task.retry_tick {
            return true;
        }
        if task.approach_failures >= MAX_APPROACH_FAILURES {
            return false;
        }
        task.retry_tick = self.tick.0 + u64::from(self.config.tick_hz);
        // Every retry counts, accepted or not: the order it issues may only be
        // waiting for its route, which can still fail. Contact with the fish
        // resets the count, not an accepted order.
        task.approach_failures += 1;
        if self.approach_resource(id, task.tile).is_ok() {
            task.work_position = self.movement_order(id).map(|o| o.destination);
            if let Some(&index) = self.lookup.get(&id) {
                self.units[index].state.task = UnitTask::Moving;
            }
        }
        true
    }

    pub(crate) fn approach_resource(
        &mut self,
        id: EntityId,
        target: TileCoord,
    ) -> Result<(), EconomyError> {
        let candidates = self.resource_work_positions(id, target);
        self.approach_work_spots(id, &candidates, false)
    }

    // A worker retrying after a delivery is no longer inside the Steward's
    // order. Reject sealed contacts here too. A moving worker can change
    // origin when the new trip interrupts its previous walk.
    fn check_work_contacts(&self, unit: &crate::GameUnit) -> bool {
        self.economy.stewards.automatic
            || (unit.kind == UnitKind::Villager
                && !unit.moving
                && !unit.planning
                && self.has_route_navigation())
    }

    pub(super) fn approach_work_spots(
        &mut self,
        id: EntityId,
        candidates: &[aoe_core::WorldPosition],
        check_reach: bool,
    ) -> Result<(), EconomyError> {
        let Some(unit) = self.unit(id) else {
            return Err(GameWorldError::Unreachable.into());
        };
        let check_reach = check_reach || self.check_work_contacts(&unit);
        let mut failure = GameWorldError::Unreachable;
        let mut checked = BTreeMap::new();
        for direct in [true, false] {
            for &at in candidates {
                if self.interaction_line_clear(unit.kind, unit.position, at) != direct {
                    continue;
                }
                if check_reach && !direct && !self.walking_contact_reachable(unit, at, &mut checked)
                {
                    continue;
                }
                match self.issue_trip_move(id, at) {
                    Ok(_) => return Ok(()),
                    Err(error) => {
                        failure = error;
                        // A ship's spots are adjacent water tiles: one proven
                        // unreachable puts the fish in another body of water.
                        if matches!(
                            error,
                            GameWorldError::PathBudgetExceeded | GameWorldError::Environment(_)
                        ) || (unit.kind.is_naval() && error == GameWorldError::Unreachable)
                        {
                            return Err(error.into());
                        }
                    }
                }
            }
        }
        Err(failure.into())
    }
}

fn near_worksite(from: TileCoord, target: TileCoord) -> bool {
    from.x.abs_diff(target.x).max(from.y.abs_diff(target.y)) <= 3
}
