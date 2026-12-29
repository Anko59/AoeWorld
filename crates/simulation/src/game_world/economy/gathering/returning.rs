//! Shared drop-off trips for map resources, farms and carcasses.
use super::*;
use crate::BuildingKind;

impl GameWorld {
    pub(super) fn at_dropoff(&self, unit: crate::GameUnit, task: &GatherTask) -> bool {
        task.dropoff
            // This predicate reads geometry and completion, not projected
            // work or queue progress. Avoid cloning an actively training TC.
            .and_then(|id| self.economy.buildings.get(&id))
            .is_some_and(|building| {
                building.player == unit.player
                    && building.is_complete()
                    && self.accepts_delivery(building.player, building.kind, task.kind)
                    && super::super::placement::adjacent(
                        building.footprint,
                        unit.position.tile_floor(),
                    )
            })
    }

    /// Dispatch an unattached load through the same admission and contact
    /// rules as a gatherer's regular trip. A failed dispatch leaves the load
    /// with the worker and reserves no job.
    pub(crate) fn issue_cargo_return(&mut self, id: EntityId) -> Result<(), EconomyError> {
        self.return_cargo(id, None)
    }

    /// As `issue_cargo_return`, to the building `to` as long as it takes the load.
    pub(super) fn return_cargo(
        &mut self,
        id: EntityId,
        to: Option<EntityId>,
    ) -> Result<(), EconomyError> {
        let unit = self
            .unit(id)
            .filter(|u| u.hp > 0 && !self.embarked(id))
            .ok_or(EconomyError::UnknownEntity)?;
        if !matches!(unit.kind, UnitKind::Villager | UnitKind::FishingShip) {
            return Err(EconomyError::WrongUnitKind);
        }
        let load = unit.carried.ok_or(EconomyError::InvalidTarget)?;
        if self.economy.gatherers.len() >= self.economy.limits.gatherers {
            return Err(EconomyError::Capacity);
        }
        let mut task = GatherTask::new(DELIVERY_ONLY, unit.position.tile_floor(), load.kind, None);
        task.ordered_dropoff = to;
        // To a building its owner chose it also waits for a free place or a route.
        if !self.begin_return(id, &mut task)
            || (task.phase != GatherPhase::Returning && to.is_none())
        {
            return Err(EconomyError::InvalidTarget);
        }
        self.stop_stray_clock(id);
        self.economy.gatherers.insert(id, task);
        self.index_destination(id);
        Ok(())
    }

    pub(super) fn begin_return(&mut self, id: EntityId, task: &mut GatherTask) -> bool {
        let _span = self.part_span("gather_return");
        if let Some(keep) = self.office_return(id, task) {
            return keep;
        }
        let Some(unit) = self.unit(id) else {
            return false;
        };
        let from = unit.position.tile_floor();
        // Buildings come from the shared drop-off rule; only the failed or
        // blocked perimeter tiles of each are skipped.
        // Nearest first; a building's eligibility is checked only when the
        // attempts reach it (#978: checking the player's every drop-off for
        // each return was most of gathering on the 5x save).
        let chosen = self.chosen_dropoff(unit.player, task);
        let order = chosen.map_or_else(
            || self.dropoff_order(unit.player, from, task.kind),
            |to| vec![to],
        );
        // Its owner's choice may be a Dock whatever food the villager carries.
        let fish = task.fish.is_some() || chosen.is_some();
        let mut has_dropoff = false;
        self.count_gather(Count::Returns, 1);
        let farmer = u64::from(task.farm.is_some());
        self.count_gather(Count::FarmReturns, farmer);
        // Ranking a building's perimeter sweeps nearby bodies per tile, so
        // buildings are ranked only as the attempts reach them, nearest first.
        // Tiles that failed before this call stay excluded; the same tile
        // listed by two adjacent buildings is still tried under each.
        let failed_before = task.failed_dropoffs.clone();
        let mut untried = false;
        let mut pocket = None;
        let mut probed_origin = false;
        'buildings: for (at, &building) in order.iter().enumerate() {
            if !self.return_dropoff_allowed(id, unit, fish, building) {
                continue;
            }
            has_dropoff = true;
            self.count_gather(Count::ReturnBuildings, 1);
            let tiles = self.dropoff_tiles(id, building, &failed_before, from);
            for (n, &tile) in tiles.iter().enumerate() {
                let known = self.reject_known_unreachable_task_move(id, tile, pocket.as_ref());
                let issued = if known {
                    self.count_gather(Count::ReturnKnownUnreachable, 1);
                    Err(GameWorldError::Unreachable)
                } else {
                    self.count_gather(Count::ReturnRoutes, 1);
                    self.count_gather(Count::FarmReturnRoutes, farmer);
                    position(tile).and_then(|destination| self.issue_trip_move(id, destination))
                };
                // Only a fresh failure with candidates left pays for a source
                // flood; cached failures stay cheap. The component lives for
                // this choice, so ground edits cannot leave a stale proof.
                if issued == Err(GameWorldError::Unreachable)
                    && !known
                    && !probed_origin
                    && (n + 1 < tiles.len() || at + 1 < order.len())
                {
                    probed_origin = true;
                    pocket = self
                        .route_origin_pocket(unit.kind, from, unit.player)
                        .ok()
                        .flatten();
                }
                if let Err(error) = issued
                    && !known
                {
                    self.count_gather(
                        match error {
                            GameWorldError::Unreachable => Count::ReturnUnreachable,
                            GameWorldError::InvalidPosition => Count::ReturnInvalid,
                            _ => Count::ReturnOther,
                        },
                        1,
                    );
                }
                if issued.is_ok() {
                    self.start_walk_timer(id, task);
                    task.phase = GatherPhase::Returning;
                    task.dropoff = Some(building);
                    task.return_target = Some(tile);
                    if let Some(&index) = self.lookup.get(&id) {
                        self.units[index].state.task = UnitTask::Returning;
                    }
                    return true;
                }
                task.failed_dropoffs.insert(tile);
                if self.fast_route_allowance() == 0 {
                    // Untried candidates keep the job: the rest of this
                    // perimeter or any later building's.
                    let failed = &task.failed_dropoffs;
                    let later: Vec<_> = order[at + 1..]
                        .iter()
                        .copied()
                        .filter(|&later| self.return_dropoff_allowed(id, unit, fish, later))
                        .collect();
                    has_dropoff |= !later.is_empty();
                    untried = tiles[n + 1..].iter().any(|t| !failed.contains(t))
                        || later.iter().any(|&later| {
                            !self.dropoff_tiles_unranked(id, later, failed).is_empty()
                        });
                    break 'buildings;
                }
            }
        }
        task.phase = GatherPhase::WaitingDropoff;
        task.dropoff = None;
        task.return_target = None;
        task.retry_tick = self.tick.0.saturating_add(u64::from(self.config.tick_hz));
        if let Some(&index) = self.lookup.get(&id) {
            self.clear_planner(index);
            self.units[index].order = None;
            self.units[index].route.clear();
            self.units[index].state.moving = false;
            self.units[index].state.planning = false;
            self.units[index].state.task = UnitTask::Carrying;
            self.refresh_spacing_order(id);
        }
        // A full farmer keeps its paid plot while a blocked Town Center
        // waits for a route or replacement drop-off. Other exhausted node
        // jobs can release their reservations and choose another resource.
        task.farm.is_some() || !has_dropoff || untried
    }

    /// Whether `unit` may return to `building`: inside a managed worker's
    /// domain, and a Dock only for a fishing load (always for a fishing ship).
    fn return_dropoff_allowed(
        &self,
        id: EntityId,
        unit: crate::GameUnit,
        fish: bool,
        building: EntityId,
    ) -> bool {
        self.economy.buildings.get(&building).is_some_and(|b| {
            self.managed_target_allowed(id, position(b.footprint.min).unwrap_or(unit.position))
                && if unit.kind == UnitKind::FishingShip {
                    b.kind == super::super::BuildingKind::Dock
                } else {
                    b.kind != super::super::BuildingKind::Dock || fish
                }
        })
    }

    /// A drop-off's usable perimeter tiles: passable, unblocked, not failed
    /// before this trip and inside a managed worker's domain.
    pub(super) fn dropoff_tiles_unranked(
        &self,
        id: EntityId,
        building: EntityId,
        failed: &std::collections::BTreeSet<TileCoord>,
    ) -> Vec<TileCoord> {
        let (Some(unit), Some(footprint)) =
            (self.unit(id), self.building(building).map(|b| b.footprint))
        else {
            return Vec::new();
        };
        let mut tiles = perimeter(footprint);
        tiles.retain(|tile| {
            self.unit_tile_passable(unit.kind, *tile, &|| false)
                .unwrap_or(false)
                && !self.economy.blocked_tiles.contains(tile)
                && !failed.contains(tile)
                && self.managed_target_allowed(id, position(*tile).unwrap_or(unit.position))
        });
        tiles
    }

    /// The same tiles, free work spots first, then nearest to `from`.
    pub(super) fn dropoff_tiles(
        &self,
        id: EntityId,
        building: EntityId,
        failed: &std::collections::BTreeSet<TileCoord>,
        from: TileCoord,
    ) -> Vec<TileCoord> {
        let mut tiles = self.dropoff_tiles_unranked(id, building, failed);
        self.count_gather(Count::ReturnTiles, tiles.len() as u64);
        // Stable like `sort_by_key`, but a sweep of nearby bodies per tile
        // runs once instead of once per comparison.
        tiles.sort_by_cached_key(|tile| {
            (
                self.work_spot_busy(*tile, id),
                distance_squared(from, *tile),
                tile.y,
                tile.x,
            )
        });
        tiles
    }

    /// An interrupted trip to a node emptied on the way is ready for the
    /// gatherer's normal replacement step. A load going home still travels.
    pub(in crate::game_world) fn spent_gather_approach(&self, id: EntityId) -> bool {
        self.economy.gatherers.get(&id).is_some_and(|task| {
            task.phase == GatherPhase::Approaching
                && task.farm.is_none()
                && task.animal.is_none()
                && self.task_remaining(task) == Some(0)
        })
    }

    pub(super) fn task_remaining(&self, task: &GatherTask) -> Option<u16> {
        if let Some(animal) = task.animal {
            return Some(self.animal(animal).map_or(0, |a| a.food_remaining));
        }
        match task.farm {
            Some(farm) => self.farm_remaining(farm),
            None => self.resource_remaining(task.node),
        }
    }

    pub(super) fn resume_resource(&mut self, id: EntityId, task: &mut GatherTask) -> bool {
        if task.node == DELIVERY_ONLY {
            return false;
        }
        if task.animal.is_some() {
            if self.task_remaining(task).is_some_and(|left| left > 0)
                && !self.walking_resource_refused(id, task.tile)
                && self.resource_has_work_spot(id, task.tile)
            {
                return self.restart_approach(id, task);
            }
            return self.replacement_animal(id, task);
        }
        if let Some(farm) = task.farm {
            // A spent farm is removed once its farmer has delivered; farms are
            // not replaced by a neighbour because they are worked by choice.
            if self.farm_remaining(farm).is_some_and(|food| food > 0) {
                return self.restart_approach(id, task);
            }
            if self.reseed_farm(id, farm) {
                return false;
            }
            let spent_trap = self
                .building(farm)
                .filter(|b| b.kind == BuildingKind::FishTrap && b.food_remaining == Some(0))
                .map(|b| (b.player, b.footprint));
            self.remove_building(farm);
            if let Some((player, footprint)) = spent_trap {
                self.steward_rebuild_fish_trap(player, id, footprint);
            }
            return false;
        }
        if self.resource_remaining(task.node) == Some(0) {
            if task.fish.is_none() {
                return self.replacement_resource(id, task);
            }
            return self.replacement_fish(id, task);
        }
        self.restart_approach(id, task)
    }

    pub(super) fn replacement_fish(&mut self, id: EntityId, task: &mut GatherTask) -> bool {
        let Some(next) = self.nearest_fish(id, task.tile, task.node) else {
            return false;
        };
        task.node = next.id;
        task.tile = next.tile;
        task.fish = self.fish_object(next.id);
        self.restart_approach(id, task)
    }

    pub(super) fn restart_approach(&mut self, id: EntityId, task: &mut GatherTask) -> bool {
        let parked = self.office_approach(id, task);
        if !parked
            && ((task.farm.is_none()
                && task.animal.is_none()
                && task.fish.is_none()
                && !self.known_work_slot(task.node, task.kind, id))
                || self.approach_resource(id, task.tile).is_err())
        {
            if !(task.farm.is_none() && task.animal.is_none() && task.fish.is_none()) {
                return false;
            }
            let queued = self.known_work_slot(task.node, task.kind, id)
                && (self.units[self.lookup[&id]].last_movement_error.is_none()
                    || self.gather_traffic_blocked(id))
                && self.queue_resource_approach(id, task.tile);
            if !queued {
                return self.replacement_resource(id, task);
            }
        }
        if !parked {
            task.office_spot = None;
            task.work_position = self
                .movement_order(id)
                .map(|o| o.destination)
                .or_else(|| self.unit(id).map(|u| u.position));
            self.start_walk_timer(id, task);
        }
        task.phase = GatherPhase::Approaching;
        task.dropoff = None;
        task.return_target = None;
        task.credits = 0;
        task.retry_tick = 0;
        if let Some(&index) = self.lookup.get(&id) {
            self.units[index].state.task = task
                .animal
                .map_or(UnitTask::Moving, |animal| self.carcass_walk_task(animal));
        }
        true
    }

    pub(super) fn replacement_animal(&mut self, id: EntityId, task: &mut GatherTask) -> bool {
        let (Some(player), Some(kind), Some(animal)) = (
            self.unit(id).map(|u| u.player),
            task.carcass_kind,
            task.animal,
        ) else {
            return false;
        };
        let Some(next) = self.next_food_animal(player, task.tile, kind, animal, id) else {
            return false;
        };
        if next.hp == 0 && next.task == crate::AnimalTask::Carcass {
            task.animal = Some(next.id);
            task.carcass_kind = Some(next.kind);
            task.tile = next.position.tile_floor();
            return self.restart_approach(id, task);
        }
        // Hand the living target to the ordinary hunt/lead/kill state machine.
        let _ = self.issue_hunt(player, &[id], next.id);
        false
    }
}
