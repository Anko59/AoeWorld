//! Office mode (#1370 B2): a gatherer no person watches does not walk its
//! trips. At its work spot on a map resource, fish or a farm, with a
//! finished drop-off it may use (a fishing ship: a Dock on its water), it
//! banks one load a trip (from a farm, what it has grown, up to a load) and
//! dozes in between: no step, no route. A trip is the work of a full load
//! at its gather rate plus the way out and back at its speed,
//! `DETOUR_PERCENT` of the straight line. Watched again, given an order or
//! out of resource, it takes the ordinary step from where it stands. Like
//! the unwatched tier, nothing changes without a human seat. Not an exact
//! shortcut: the replay oracle of work sleep turns it off
//! (`set_unwatched_trips`), as it does with sleep off.
use super::*;
use aoe_core::FIXED_SUBUNITS_PER_TILE;

/// The walk of an unwatched trip over the straight line, out and back.
const DETOUR_PERCENT: u64 = 110;

/// An unwatched gatherer's trips: when the next load is banked, and what
/// it was started with, which any change ends.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RemoteTrip {
    pub(crate) due: u64,
    period: u64,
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

    /// Runs the trips of an unwatched gatherer on its visit. False: it takes
    /// the ordinary step.
    pub(super) fn remote_gather(
        &mut self,
        id: EntityId,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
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
                self.next_trip(id, trip, sink);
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
                let walked = (self.tick.0 + trip.period).saturating_sub(trip.due);
                retime && self.start_trips(id, index, walked)
            }
            None => self.start_trips(id, index, 0),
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
            && self.building(trip.dropoff).is_some_and(|b| b.is_complete())
            && self.task_remaining(task).is_some_and(|left| left > 0)
    }

    /// Banks the load due now, or dozes until it is.
    fn next_trip(
        &mut self,
        id: EntityId,
        mut trip: RemoteTrip,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
    ) {
        if self.tick.0 >= trip.due {
            let Some(task) = self.economy.gatherers.get(&id) else {
                return;
            };
            let (node, farm, kind, source) = (task.node, task.farm, task.kind, task.tile);
            let amount = match farm {
                // A farm yields what it has grown, one food at a time.
                Some(farm) => (0..trip.load)
                    .take_while(|_| self.deplete_farm(farm).is_some())
                    .count() as u16,
                None => match self.prepare_resource_depletion(node, trip.load) {
                    Ok(mutation) if sink(&mutation) => {
                        let depletion = mutation.commit();
                        self.economy.depletions.push(depletion);
                        depletion.removed
                    }
                    _ => 0,
                },
            };
            if amount > 0 {
                let load = CarriedResource { kind, amount };
                self.record_worker_delivery(trip.unit.player, trip.unit.kind, load, Some(source));
            }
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
    fn trip_dropoff(
        &self,
        unit: &crate::GameUnit,
        task: &GatherTask,
    ) -> Option<crate::GameBuilding> {
        let from = unit.position.tile_floor();
        let ship = unit.kind == UnitKind::FishingShip;
        self.dropoff_order(unit.player, from, task.kind)
            .into_iter()
            .filter_map(|id| self.building(id))
            .find(|b| {
                let dock = b.kind == crate::BuildingKind::Dock;
                if ship {
                    dock && crate::game_world::economy::placement::perimeter(b.footprint)
                        .into_iter()
                        .any(|tile| {
                            self.unit_tile_passable(unit.kind, tile, &|| false)
                                .unwrap_or(false)
                                && !self.naval_route_disconnected(from, tile)
                        })
                } else {
                    !dock || task.fish.is_some()
                }
            })
            .map(|b| b.into_owned())
    }

    /// The first trip of a villager or fishing ship that works a map
    /// resource, fish or a farm, unwatched, with no order and a finished
    /// drop-off for it; false when it does not qualify.
    /// `walked`: ticks of a trip timed before, kept towards the first one.
    fn start_trips(&mut self, id: EntityId, index: usize, walked: u64) -> bool {
        let Some(task) = self.economy.gatherers.get(&id) else {
            return false;
        };
        let stored = &self.units[index];
        let unit = stored.state;
        if !matches!(unit.kind, UnitKind::Villager | UnitKind::FishingShip)
            || task.phase != GatherPhase::Gathering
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
        let Some(dropoff) = self.trip_dropoff(&unit, task) else {
            return false;
        };
        let rate = self.gather_tick_rate(index, task);
        let load = self.gather_task_capacity(&unit, task);
        if rate == 0 || load == 0 {
            return false;
        }
        let threshold = u64::from(self.config.tick_hz) * 1_000_000;
        let work = (u64::from(load) * threshold).div_ceil(rate);
        let tiles =
            super::super::dropoff::ring_distance(dropoff.footprint, unit.position.tile_floor())
                .isqrt();
        let (subunits, ticks) = self.movement_speed(unit.kind, unit.player);
        let walk = (2 * tiles * FIXED_SUBUNITS_PER_TILE as u64 * DETOUR_PERCENT * ticks)
            .div_ceil(100 * subunits.max(1));
        let trip = RemoteTrip {
            due: self.tick.0 + (work + walk).saturating_sub(walked),
            period: work + walk,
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
}
