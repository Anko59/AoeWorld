//! Office mode (#1370 B2): a gatherer no person watches does not walk its
//! trips. At work on a map resource, fish or a farm, with a finished
//! drop-off it may use (a fishing ship: a Dock on its water), it banks one
//! load a trip (from a farm, what it has grown, up to a load) and dozes in
//! between: no step, no route. A trip is the work of a full load at its
//! gather rate plus the way from the work site to that drop-off and back at
//! its speed, at the pace this game's walking gatherers take (`WalkPace`). Its walks are not
//! walked either (B2b): sent to work, it stops where it stands and its first
//! load also waits for the way there; carrying a load home, it banks it
//! where it stands. It stays parked at that spot. Watched again (a view at
//! unit zoom wakes it), given an order or out of resource, it takes the
//! ordinary step from where it stands and walks to its work. Like the
//! unwatched tier, nothing changes without a human seat. Not an exact
//! shortcut: the replay oracle of work sleep turns it off
//! (`set_unwatched_trips`), as it does with sleep off.
use super::*;
use aoe_core::FIXED_SUBUNITS_PER_TILE;

mod pace;
mod spots;
pub(crate) use pace::WalkPace;
pub(crate) use spots::ParkedSpots;

/// An unwatched gatherer's trips: when the next load is banked, and what
/// it was started with, which any change ends.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RemoteTrip {
    pub(crate) due: u64,
    period: u64,
    /// Excludes the approach and any work already carried into this trip.
    current_period: u64,
    /// Ticks of the round-trip walk between work and the drop-off.
    walk: u64,
    load: u16,
    dropoff: EntityId,
    researched: u128,
    unit: crate::GameUnit,
}

impl GameWorld {
    /// On by default. Off, an unwatched gatherer walks its trips as a
    /// watched one does (the replay oracle). CI's middle and late stages
    /// lost 32% and 57% of delivery with trips on (#1382) while research
    /// ended every trip begun before it and the Steward's watchdog stopped
    /// gatherers between their banked loads; both now keep the trip.
    pub fn set_unwatched_trips(&mut self, enabled: bool) {
        self.economy.no_trips = !enabled;
    }

    /// Unwatched gatherers whose banked trip is on its way home with a load
    /// (the last half of the walk): the `Returning` villagers of the trips
    /// that never take that task (the late-game benchmark census).
    pub fn trips_on_return_leg(&self) -> usize {
        let now = self.tick.0;
        self.economy
            .gatherers
            .values()
            .filter_map(|task| task.remote)
            .filter(|trip| trip.due.saturating_sub(now) <= trip.walk / 2)
            .count()
    }

    /// Runs the trips of an unwatched gatherer on its visit. False: it takes
    /// the ordinary step.
    pub(super) fn remote_gather(
        &mut self,
        id: EntityId,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
        changed: &mut Vec<EntityId>,
    ) -> bool {
        if self.vision.human_seats.is_empty() || self.economy.no_sleep || self.economy.no_trips {
            return false;
        }
        let (Some(&index), Some(task)) = (self.lookup.get(&id), self.economy.gatherers.get(&id))
        else {
            return false;
        };
        match task.remote {
            Some(trip) if self.trip_holds(index, task, &trip) => {
                self.next_trip(id, trip, sink, changed);
                true
            }
            Some(trip) => {
                // A technology or a nudge changes only the timing: the trip
                // is timed again and keeps the part already walked. A
                // reason to stop (an order, a person looking, no resource
                // or drop-off) ends it.
                let retime = self.trip_may_continue(index, task, &trip);
                self.economy
                    .gatherers
                    .update_progress(&id, |task| task.remote = None);
                // Carry elapsed time or the outstanding approach into the new timing.
                let now = self.tick.0;
                let walked = (now + trip.current_period).saturating_sub(trip.due);
                let ahead = trip.due.saturating_sub(now + trip.current_period);
                retime && self.start_trips(id, index, walked, ahead)
            }
            None => self.start_trips(id, index, 0, 0),
        }
    }

    /// Nothing the trips were timed with has changed, and no person looks.
    fn trip_holds(&self, index: usize, task: &GatherTask, trip: &RemoteTrip) -> bool {
        let stored = &self.units[index];
        stored.state == trip.unit
            && self
                .player_economy(stored.state.player)
                .is_some_and(|p| p.researched == trip.researched)
            && self.trip_may_continue(index, task, trip)
    }

    /// No order, no person looking, a finished drop-off and resource left.
    fn trip_may_continue(&self, index: usize, task: &GatherTask, trip: &RemoteTrip) -> bool {
        let stored = &self.units[index];
        stored.order.is_none()
            && !self.watched_tile(stored.state.position.tile_floor())
            && !self.watched_tile(task.tile)
            && self.building(trip.dropoff).is_some_and(|b| b.is_complete())
            && self.task_remaining(task).is_some_and(|left| left > 0)
    }

    /// Banks the load due now, or dozes until it is.
    fn next_trip(
        &mut self,
        id: EntityId,
        mut trip: RemoteTrip,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
        changed: &mut Vec<EntityId>,
    ) {
        if self.tick.0 >= trip.due {
            let Some(task) = self.economy.gatherers.get(&id) else {
                return;
            };
            let (kind, tile, woodlot) = (task.kind, task.tile, task.woodlot);
            let remaining = self.task_remaining(task).unwrap_or_default();
            let carried = trip.unit.carried.map_or(0, |cargo| cargo.amount);
            let gathered = self
                .harvest(
                    trip.unit.player,
                    task.gather_source(trip.unit.kind),
                    task.target(),
                    remaining,
                    trip.load.saturating_sub(carried),
                    sink,
                )
                .map_or(0, |(cargo, _)| cargo);
            let amount = carried + gathered;
            if amount > 0 {
                let load = CarriedResource { kind, amount };
                let player = trip.unit.player;
                let wood = |w: &GameWorld| w.player_economy(player).map_or(0, |p| p.stockpile.wood);
                let before = if woodlot { wood(self) } else { 0 };
                if self.record_worker_delivery(player, trip.unit.kind, load, Some(tile))
                    && carried > 0
                {
                    self.units[self.lookup[&id]].state.carried = None;
                    trip.unit.carried = None;
                    changed.push(id);
                }
                if woodlot {
                    let paid = wood(self).saturating_sub(before);
                    self.route_metrics.woodlot_paid += u64::from(paid);
                    self.route_metrics.woodlot_returns += u64::from(paid > 0);
                }
            }
            trip.current_period = trip.period;
            trip.due = trip.due.saturating_add(trip.period);
        }
        self.economy
            .gatherers
            .update_progress(&id, |task| task.remote = Some(trip));
        self.economy.gatherers.doze_until(id, trip.due);
    }

    /// A gatherer at work holds no drop-off yet: the nearest one it may turn
    /// back to, by a return's rule (`return_dropoff_allowed`): a ship only a
    /// Dock its water reaches, a villager a Dock only with fish.
    /// The answer is kept per site (`TripDropoffs`) and read back while its
    /// drop-off stands finished and owned.
    fn trip_dropoff(
        &mut self,
        unit: &crate::GameUnit,
        task: &GatherTask,
    ) -> Option<crate::GameBuilding> {
        let site = (task.tile, task.kind, task.fish.is_some());
        self.trip_dropoff_at(unit, site)
    }

    /// `trip_dropoff` for a work site: its tile, resource and whether it is fish.
    fn trip_dropoff_at(
        &mut self,
        unit: &crate::GameUnit,
        (tile, kind, fish): (TileCoord, ResourceKind, bool),
    ) -> Option<crate::GameBuilding> {
        use crate::game_world::economy::TripSite;
        let key = if unit.kind == UnitKind::FishingShip {
            TripSite::Water((tile, kind))
        } else {
            TripSite::Land((tile, kind, fish))
        };
        let kept = self.economy.trip_dropoffs.get(unit.player, key);
        match kept {
            Some(None) => return None,
            Some(Some(id)) => {
                if let Some(b) = self
                    .building(id)
                    .filter(|b| b.player == unit.player && b.is_complete())
                {
                    return Some(b.into_owned());
                }
            }
            None => {}
        }
        let found = self.find_trip_dropoff(unit, (tile, kind, fish));
        self.economy
            .trip_dropoffs
            .insert(unit.player, key, found.as_ref().map(|b| b.id));
        found
    }

    fn find_trip_dropoff(
        &self,
        unit: &crate::GameUnit,
        (from, kind, fish): (TileCoord, ResourceKind, bool),
    ) -> Option<crate::GameBuilding> {
        // From the work site: a parked gatherer may stand elsewhere.
        if unit.kind != UnitKind::FishingShip {
            let id = self.nearest_land_dropoff(unit.player, from, kind, fish)?;
            return self.building(id).map(|b| b.into_owned());
        }
        self.trip_dock_order(unit.player, from, kind)
            .into_iter()
            .filter_map(|id| self.building(id))
            .find(|b| {
                crate::game_world::economy::placement::perimeter(b.footprint)
                    .into_iter()
                    .any(|tile| {
                        self.unit_tile_passable(unit.kind, tile, &|| false)
                            .unwrap_or(false)
                            && !self.naval_route_disconnected(from, tile)
                    })
            })
            .map(|b| b.into_owned())
    }

    /// The first trip of a villager or fishing ship that works a map
    /// resource, fish or a farm, unwatched, with no order and a finished
    /// drop-off for it; false when it does not qualify.
    /// `walked`: ticks of a trip timed before, kept towards the first one;
    /// `ahead`: ticks of the way to work it had still to walk.
    pub(super) fn start_trips(
        &mut self,
        id: EntityId,
        index: usize,
        walked: u64,
        ahead: u64,
    ) -> bool {
        let Some(task) = self.economy.gatherers.get(&id) else {
            return false;
        };
        let stored = &self.units[index];
        let unit = stored.state;
        // An approach that stopped where it stood (`office_approach`) or
        // arrived: its trips start here, the way there timed in.
        let parked = task.phase == GatherPhase::Approaching
            && stored.last_movement_error.is_none()
            && task.animal.is_none();
        if !matches!(unit.kind, UnitKind::Villager | UnitKind::FishingShip)
            || !(task.phase == GatherPhase::Gathering || parked)
            || task.sleep.is_some()
            || task.animal.is_some()
            || stored.order.is_some()
            || unit.moving
            || unit.planning
            || self.watched_tile(unit.position.tile_floor())
            || !self.task_remaining(task).is_some_and(|left| left > 0)
        {
            return false;
        }
        let site = (task.tile, task.kind, task.fish.is_some());
        let Some(dropoff) = self.trip_dropoff_at(&unit, site) else {
            return false;
        };
        let Some(task) = self.economy.gatherers.get(&id) else {
            return false;
        };
        let to = task.office_contact();
        let Some((work, walk, load)) = self.trip_times(index, task, to, dropoff.footprint) else {
            return false;
        };
        // Reprice missing work on every wake without counting cargo as elapsed travel.
        let current_period = walk
            + unit.carried.map_or(work, |cargo| {
                let missing = u64::from(load.saturating_sub(cargo.amount));
                let threshold = u64::from(self.config.tick_hz) * 1_000_000;
                (missing * threshold).div_ceil(self.gather_tick_rate(index, task))
            });
        let mut way_there = ahead;
        if task.phase == GatherPhase::Approaching {
            let from = unit.position.tile_floor();
            let tiles = from.x.abs_diff(to.x).max(from.y.abs_diff(to.y));
            way_there = self.office_walk_ticks(&unit, u64::from(tiles));
            let at_work = self.working_task(task);
            self.economy.gatherers.update_progress(&id, |task| {
                task.phase = GatherPhase::Gathering;
                task.approach_failures = 0;
            });
            self.units[index].state.task = at_work;
        }
        let unit = self.units[index].state;
        // An entire restored village used to leave its fields on one
        // tick. Spread departures across the first second once, keeping
        // paid travel and the complete period of each subsequent trip.
        let delay = if self.order_diagnostics.restoring_jobs {
            u64::from(id.0) % u64::from(self.config.tick_hz)
        } else {
            0
        };
        self.route_metrics.departure_delay += delay;
        let trip = RemoteTrip {
            due: self.tick.0 + delay + way_there + current_period.saturating_sub(walked),
            current_period,
            period: work + walk,
            walk,
            load,
            dropoff: dropoff.id,
            researched: self.player_economy(unit.player).map_or(0, |p| p.researched),
            unit,
        };
        self.economy
            .gatherers
            .update_progress(&id, |task| task.remote = Some(trip));
        self.economy.gatherers.doze_until(id, trip.due);
        true
    }

    /// A trip's work at the site and walk out and back to the drop-off whose
    /// footprint is `dropoff`, in ticks, and its load; None with no rate or
    /// no load.
    fn trip_times(
        &self,
        index: usize,
        task: &GatherTask,
        from: TileCoord,
        dropoff: aoe_core::TileRect,
    ) -> Option<(u64, u64, u16)> {
        let unit = self.units[index].state;
        let rate = self.gather_tick_rate(index, task);
        let load = self.gather_task_capacity(&unit, task);
        if rate == 0 || load == 0 {
            return None;
        }
        let threshold = u64::from(self.config.tick_hz) * 1_000_000;
        let work = (u64::from(load) * threshold).div_ceil(rate);
        let tiles = super::super::dropoff::ring_distance(dropoff, from).isqrt();
        Some((work, 2 * self.office_walk_ticks(&unit, tiles), load))
    }

    /// The unit's index when office mode plays its walks: a villager or a
    /// fishing ship with trips on, working no animal, neither it nor its
    /// work site watched, and a human seat in the game.
    fn office_walker(&self, id: EntityId, task: &GatherTask) -> Option<usize> {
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
        // delivery now, and keep the player's own original approach.
        if self.order_diagnostics.restoring_jobs
            && (unit.carried.is_some() || self.vision.human_seats.contains(&unit.player))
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
    pub(super) fn office_approach(&mut self, id: EntityId, task: &mut GatherTask) -> bool {
        let Some(index) = self.office_walker(id, task) else {
            return false;
        };
        let unit = self.units[index].state;
        let reachable = if unit.kind.is_naval() {
            !self.naval_route_disconnected(unit.position.tile_floor(), task.tile)
        } else {
            self.walking_resource_reachable(id, task.tile)
        };
        if !reachable
            || (task.farm.is_none()
                && task.fish.is_none()
                && !self.node_has_work_slot(task.node, id))
            || !self.task_remaining(task).is_some_and(|left| left > 0)
            || self.gather_tick_rate(index, task) == 0
            || self.gather_task_capacity(&unit, task) == 0
            || self.trip_dropoff(&unit, task).is_none()
        {
            return false;
        }
        let spot = if task.farm.is_some() {
            aoe_core::WorldPosition::from_tile_center(task.tile)
                .ok()
                .map(|at| (at, 0))
        } else {
            self.office_work_spot(index, task)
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
    pub(super) fn office_return(&mut self, id: EntityId, task: &mut GatherTask) -> Option<bool> {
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
    fn park_for_trips(&mut self, index: usize) {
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
    pub(crate) fn wake_trips_in_view(&mut self, area: aoe_core::TileRect) {
        let woken: Vec<EntityId> = self
            .economy
            .gatherers
            .iter()
            .filter(|(id, task)| {
                task.remote.is_some()
                    && (area.contains(task.tile)
                        || self.lookup.get(id).is_some_and(|&i| {
                            area.contains(self.units[i].state.position.tile_floor())
                        }))
            })
            .map(|(&id, _)| id)
            .collect();
        for id in woken {
            self.economy.gatherers.wake(id);
        }
    }
}
