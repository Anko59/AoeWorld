//! Handover between physical walks and timed deliveries.
use super::*;

impl GameWorld {
    /// The unit's index when office mode plays its walks: a villager or a
    /// fishing ship with trips on, working no animal, neither it nor its
    /// work site watched, and a human seat in the game.
    pub(super) fn office_walker(&self, id: EntityId, task: &GatherTask) -> Option<usize> {
        if self.vision.human_seats.is_empty()
            || self.economy.no_sleep
            || self.economy.no_trips
            || task.animal.is_some()
            || task.node == DELIVERY_ONLY
        {
            return None;
        }
        let &index = self.lookup.get(&id)?;
        let unit = &self.units[index].state;
        // Restoring player stock runs after orders. Do not book a
        // delivery now. Keep the player's original approach unless
        // this worker was already making timed trips at save. The
        // normal work spot, route and visibility checks still apply.
        if self.order_diagnostics.restoring_jobs
            && (unit.carried.is_some()
                || (self.vision.human_seats.contains(&unit.player)
                    && self
                        .order_diagnostics
                        .restoring_trip
                        .map(|(worker, _)| worker)
                        != Some(id)))
        {
            return None;
        }
        (matches!(unit.kind, UnitKind::Villager | UnitKind::FishingShip)
            && !self.watched_tile(unit.position.tile_floor())
            && !self.watched_tile(task.tile))
        .then_some(index)
    }

    /// Office mode: a villager sent across the land to another Steward does
    /// not walk when no person watches it or the place it would go; its walk
    /// is timed instead (`steward/manager/transfer.rs`).
    pub(crate) fn office_keeps_walker(&self, id: EntityId, to: TileCoord) -> bool {
        !self.vision.human_seats.is_empty()
            && !self.economy.no_sleep
            && !self.economy.no_trips
            && !self.watched_tile(to)
            && self
                .unit(id)
                .is_some_and(|u| !self.watched_tile(u.position.tile_floor()))
    }

    /// B2b: an approach no person watches is not walked when its trips can
    /// start: the unit stops where it stands, holds a free work spot at the
    /// site as `work_position` (the spot a walking worker would have taken,
    /// so a crowded site parks no more workers than it has room for), and
    /// its next visit starts the trips (`start_trips`). False: it walks as a
    /// watched one does.
    pub(in crate::game_world::economy::gathering) fn office_approach(
        &mut self,
        id: EntityId,
        task: &mut GatherTask,
    ) -> bool {
        let Some(index) = self.office_walker(id, task) else {
            return false;
        };
        let unit = self.units[index].state;
        let reachable = if unit.kind.is_naval() {
            !self.naval_route_disconnected(unit.position.tile_floor(), task.tile)
        } else {
            // For a resource, office_work_spot checks the actual approach.
            task.farm.is_none() || self.walking_resource_reachable(id, task.tile)
        };
        if !reachable
            || (task.farm.is_none()
                && task.fish.is_none()
                && !self.known_work_slot(task.node, task.kind, id))
            || !self.task_remaining(task).is_some_and(|left| left > 0)
        {
            return false;
        }
        let Some((work, _, _)) = self.trip_work(index, task) else {
            return false;
        };
        let spot = if task.farm.is_some() {
            if self.trip_dropoff(&unit, task).is_none() {
                return false;
            }
            aoe_core::WorldPosition::from_tile_center(task.tile)
                .ok()
                .map(|at| (at, 0))
        } else {
            self.office_work_spot(index, task, work)
        };
        let Some((spot, duty)) = spot else {
            return false;
        };
        self.park_for_trips(index);
        // Its site spot is held for the share of each trip it works there
        // (`office_spot`); where it parks is its own work position, so the
        // spacing pass leaves it standing there (a nudge would end its trip).
        task.work_position = Some(self.units[index].state.position);
        task.office_spot = (duty > 0).then_some((spot, duty));
        task.walk_started = None;
        true
    }

    /// B2b: a load no person watches is banked where its carrier stands, which
    /// then goes back to work there. None: it walks it home.
    pub(in crate::game_world::economy::gathering) fn office_return(
        &mut self,
        id: EntityId,
        task: &mut GatherTask,
    ) -> Option<bool> {
        let index = self.office_walker(id, task)?;
        let unit = self.units[index].state;
        let load = unit.carried?;
        self.trip_dropoff(&unit, task)?;
        self.record_worker_delivery(unit.player, unit.kind, load, Some(task.tile))
            .then_some(())?;
        self.units[index].state.carried = None;
        self.park_for_trips(index);
        task.walk_started = None;
        task.failed_dropoffs.clear();
        task.return_target = None;
        if self.task_remaining(task).is_some_and(|left| left > 0) {
            task.phase = GatherPhase::Gathering;
            self.units[index].state.task = self.working_task(task);
            return Some(true);
        }
        Some(self.resume_resource(id, task))
    }

    /// Ends the unit's walk, if any, where it stands.
    pub(super) fn park_for_trips(&mut self, index: usize) {
        let stored = &self.units[index];
        if stored.order.is_some() || stored.state.moving || stored.state.planning {
            let id = stored.state.id;
            self.stop_movement(index);
            self.active_movers.remove(id);
        }
        self.set_movement_error(index, None);
    }

    /// A view at unit zoom arrived over `area`: the gatherers on trips that
    /// stand or work there are woken, so they end their trips and walk to
    /// work at once. One pass over the jobs, only when a view changes.
    pub(crate) fn wake_trips_in_view(&mut self, areas: &[aoe_core::TileRect]) {
        if areas.is_empty() {
            return;
        }
        // An approaching worker can be a whole province from the task.
        // Include both ends even for trips longer than a local search.
        let inside = |tile| areas.iter().any(|area| area.contains(tile));
        let world = &*self;
        let woken: Vec<EntityId> = world.economy.gatherers.par_filter_map(|id, task| {
            (task.remote.is_some()
                && (inside(task.tile)
                    || world
                        .lookup
                        .get(&id)
                        .is_some_and(|&i| inside(world.units[i].state.position.tile_floor()))))
            .then_some(id)
        });
        for id in woken {
            self.economy.gatherers.wake(id);
        }
    }
}
