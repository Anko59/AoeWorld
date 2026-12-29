//! Office mode (#1370 B2): a gatherer no person watches does not walk its
//! trips. At work on a map resource, fish or a farm, with a finished
//! drop-off it may use (a fishing ship: a Dock on its water), it banks one
//! load a trip (from a farm, what it has grown, up to a load) and dozes in
//! between: no step, no route. A trip is the work of a full load at its
//! gather rate plus the way from the work site to that drop-off and back at
//! its speed, at the pace this game's walking gatherers take (`WalkPace`). Its walks are not
//! walked either (B2b): sent to work, it stops where it stands and its first
//! load also waits for the way there; carrying a load home, it banks it
//! where it stands. Once that way is over it is set down at its work
//! (`arrival.rs`) and stays there. Watched again (a view at
//! unit zoom wakes it), given an order or out of resource, it takes the
//! ordinary step from where it stands and walks to its work. Like the
//! unwatched tier, nothing changes without a human seat. Not an exact
//! shortcut: the replay oracle of work sleep turns it off
//! (`set_unwatched_trips`), as it does with sleep off.
use super::*;
use aoe_core::FIXED_SUBUNITS_PER_TILE;

mod arrival;
mod carried;
mod destination;
mod pace;
mod snapshot;
mod spots;
#[cfg(test)]
mod tests;
pub(crate) use pace::WalkPace;
pub(crate) use spots::ParkedSpots;

/// An unwatched gatherer's trips: when the next load is banked, and what
/// it was started with, which any change ends.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RemoteTrip {
    pub(crate) due: u64,
    /// When its timed way to work is over, while its body is not there yet.
    /// Never after `due`; what it earns does not depend on it.
    pub(crate) arrives: Option<u64>,
    period: u64,
    /// Excludes the approach and any work already carried into this trip.
    current_period: u64,
    /// This worker was charged separately for the approach from its
    /// previous post. Only the return leg belongs in its first delivery.
    pub(crate) first_delivery: bool,
    /// Ticks of the round-trip walk between work and the drop-off.
    walk: u64,
    /// Credit earned per work tick before any simultaneous research wake.
    rate: u64,
    load: u16,
    /// Omitted capacity on this delivery, cleared once the load is banked.
    pub(in crate::game_world::economy) short: u16,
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
        let _span = self.part_span("gather_remote");
        if self.vision.human_seats.is_empty() || self.economy.no_sleep || self.economy.no_trips {
            return false;
        }
        let (Some(&index), Some(task)) = (self.lookup.get(&id), self.economy.gatherers.get(&id))
        else {
            return false;
        };
        let Some(mut trip) = task.remote else {
            return self.start_trips(id, index, 0, 0, false, None);
        };
        // This visit has not changed the world between checking the supply
        // and taking the load. Pass the same amount to the harvest.
        let remaining = self.trip_remaining(index, task, &trip);
        if let Some(left) = remaining
            && self.trip_clock_holds(index, &trip)
        {
            if trip.arrives.is_some_and(|at| self.tick.0 >= at)
                && !self.arrive_at_work(id, &mut trip, changed)
            {
                // Let the ordinary gathering step find a new approach.
                self.economy
                    .gatherers
                    .update_progress(&id, |task| task.remote = None);
                return false;
            }
            self.next_trip(id, trip, left, sink, changed);
            return true;
        }
        if remaining.is_none() {
            self.carry_trip_work(id, index, &trip, sink, changed);
        }
        // A technology or a nudge changes only the timing. Keep the part
        // already walked. An order, a viewer or a lost site ends the trip.
        self.economy
            .gatherers
            .update_progress(&id, |task| task.remote = None);
        let now = self.tick.0;
        let walked = (now + trip.current_period).saturating_sub(trip.due);
        let ahead = trip.due.saturating_sub(now + trip.current_period);
        remaining.is_some()
            && self.start_trips(
                id,
                index,
                walked,
                ahead,
                trip.first_delivery,
                Some(trip.short),
            )
    }

    fn trip_clock_holds(&self, index: usize, trip: &RemoteTrip) -> bool {
        let stored = &self.units[index];
        stored.state == trip.unit
            && self
                .player_economy(stored.state.player)
                .is_some_and(|p| p.researched == trip.researched)
    }

    /// The stock this trip may still draw on. A drop-off's completion
    /// state is authoritative even while its training clock sleeps.
    fn trip_remaining(&self, index: usize, task: &GatherTask, trip: &RemoteTrip) -> Option<u16> {
        let stored = &self.units[index];
        if stored.order.is_some()
            || self.watched_tile(stored.state.position.tile_floor())
            || self.watched_tile(task.tile)
            || !self.economy.buildings.get(&trip.dropoff)?.is_complete()
        {
            return None;
        }
        self.task_remaining(task).filter(|&left| left > 0)
    }

    /// Banks the load due now, or dozes until it is.
    fn next_trip(
        &mut self,
        id: EntityId,
        mut trip: RemoteTrip,
        remaining: u16,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
        changed: &mut Vec<EntityId>,
    ) {
        if self.tick.0 >= trip.due {
            let Some(task) = self.economy.gatherers.get(&id) else {
                return;
            };
            let (kind, tile, woodlot) = (task.kind, task.tile, task.woodlot);
            let origin = task.trip_origin(trip.unit.position);
            let carried = trip.unit.carried.map_or(0, |cargo| cargo.amount);
            let fish = task.fish.is_some();
            let map_node = task.farm.is_none() && !fish;
            let wanted = trip.load.saturating_sub(carried).saturating_sub(trip.short);
            let (gathered, left) = self
                .harvest(
                    trip.unit.player,
                    task.gather_source(trip.unit.kind),
                    task.target(),
                    remaining,
                    wanted,
                    sink,
                )
                .unwrap_or((0, remaining));
            // The banked load has used its work. A tree that ran out under it
            // still owes the rest.
            let owed = if left == 0 && map_node {
                wanted.saturating_sub(gathered)
            } else {
                0
            };
            self.set_trip_work(id, owed);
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
            // A final delivery ends the job now. Let the ordinary gathering
            // step replace the resource or reseed the field on the next tick.
            if left == 0 {
                self.economy
                    .gatherers
                    .update_progress(&id, |task| task.remote = None);
                return;
            }
            // Finish the paid trip before switching to a newly built camp.
            // A changed drop-off invalidates the site's cached answer, a wall
            // across the way to it the answer itself.
            let site = destination::trip_site(&trip.unit, tile, kind, fish);
            let kept = self.economy.trip_dropoffs.get(trip.unit.player, site);
            let stands = kept == Some(Some(trip.dropoff))
                && self
                    .economy
                    .buildings
                    .get(&trip.dropoff)
                    .is_some_and(|b| self.trip_way_proved(&trip.unit, origin, b.footprint));
            if !stands {
                self.economy
                    .gatherers
                    .update_progress(&id, |task| task.remote = None);
                self.start_trips(id, self.lookup[&id], 0, 0, false, Some(0));
                return;
            }
            trip.first_delivery = false;
            trip.short = 0;
            trip.current_period = trip.period;
            trip.due = trip.due.saturating_add(trip.period);
        }
        self.economy
            .gatherers
            .update_progress(&id, |task| task.remote = Some(trip));
        self.economy.gatherers.doze_until(id, trip.visit());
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
        first_delivery: bool,
        repriced: Option<u16>,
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
            || self.watched_tile(task.tile)
            || !self.task_remaining(task).is_some_and(|left| left > 0)
        {
            return false;
        }
        let site = (task.tile, task.kind, task.fish.is_some());
        let origin = task.trip_origin(unit.position);
        let Some((dropoff, footprint)) = self.trip_dropoff_at(&unit, site, origin) else {
            return false;
        };
        let Some(task) = self.economy.gatherers.get(&id) else {
            return false;
        };
        let to = task.office_contact();
        let Some((work, load, rate)) = self.trip_work(index, task) else {
            return false;
        };
        let walk = self.trip_walk(&unit, footprint)(to);
        // Reprice missing work on every wake without counting cargo as elapsed travel.
        // An approaching worker starts at its post, not the drop-off.
        // Debit the approach below, work here, then travel home. Only
        // subsequent loads also need the walk out from the drop-off.
        // A new speed or technology keeps this distinction on retiming.
        let first_delivery = first_delivery || parked;
        let haul = if first_delivery { walk / 2 } else { walk };
        // A re-timed or saved trip retains its parcel. For new work that
        // lacks a deadline, vary the first load and debit only its work.
        // Include workers parked by their first gathering visit after load.
        let booked = repriced.or_else(|| {
            self.order_diagnostics
                .restoring_trip
                .filter(|&(worker, _)| worker == id)
                .map(|(_, short)| short)
        });
        let spread = booked.is_none()
            && (self.order_diagnostics.restoring_jobs
                || self
                    .order_diagnostics
                    .restored_at
                    .is_some_and(|at| self.tick.0 <= at + 1));
        let to_gather = load.saturating_sub(unit.carried.map_or(0, |cargo| cargo.amount));
        let short = if spread && to_gather > 1 {
            let mixed = u64::from(id.0).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32;
            (mixed % u64::from(to_gather)) as u16
        } else {
            booked.unwrap_or(0).min(to_gather.saturating_sub(1))
        };
        let current_period = haul
            + if unit.carried.is_some() || short > 0 {
                let threshold = u64::from(self.config.tick_hz) * 1_000_000;
                (u64::from(to_gather - short) * threshold).div_ceil(rate)
            } else {
                work
            };
        // Work already done on an emptied tree is not done again.
        let current_period =
            current_period - self.carried_ticks(index, task).min(current_period - haul);
        let reservation = task.office_spot;
        let mut way_there = ahead;
        if task.phase == GatherPhase::Approaching {
            let from = unit.position.tile_floor();
            way_there = self.trip_leg(&unit)(from, to);
            let at_work = self.working_task(task);
            self.economy.gatherers.update_progress(&id, |task| {
                task.phase = GatherPhase::Gathering;
                task.approach_failures = 0;
            });
            self.units[index].state.task = at_work;
        }
        // Spread the discrete piece boundaries over the time of one piece.
        let delay = if spread {
            let piece = work / u64::from(load);
            let mixed = u64::from(id.0).wrapping_mul(0xD6E8_FEB8_6659_FD93) >> 32;
            mixed % piece.max(u64::from(self.config.tick_hz))
        } else {
            0
        };
        self.route_metrics.departure_delay += delay;
        // A shorter haul occupies the spot for more of each trip. If it
        // no longer fits, leave the job awake for ordinary contact selection.
        if let Some(old) = reservation {
            let Some(spot) = self.economy.gatherers.parked.resize(old, work, walk) else {
                return false;
            };
            self.economy
                .gatherers
                .update_progress(&id, |task| task.office_spot = Some(spot));
        }
        let due = self.tick.0 + delay + way_there + current_period.saturating_sub(walked);
        let approaching = !self.stands_at_work(index);
        if approaching {
            self.units[index].state.task = crate::UnitTask::Moving;
        }
        let unit = self.units[index].state;
        let mut trip = RemoteTrip {
            due,
            arrives: None,
            current_period,
            first_delivery,
            period: work + walk,
            walk,
            rate,
            load,
            short,
            dropoff,
            researched: self.player_economy(unit.player).map_or(0, |p| p.researched),
            unit,
        };
        if approaching {
            trip.arrives = Some(trip.arrival_tick(self.tick.0));
        }
        self.economy
            .gatherers
            .update_progress(&id, |task| task.remote = Some(trip));
        self.economy.gatherers.doze_until(id, trip.visit());
        true
    }

    /// The time to fill one load, its size and the rate for a partial load.
    /// All spots on a site have the same worker and resource.
    fn trip_work(&self, index: usize, task: &GatherTask) -> Option<(u64, u16, u64)> {
        let unit = self.units[index].state;
        let rate = self.gather_tick_rate(index, task);
        let load = self.gather_task_capacity(&unit, task);
        if rate == 0 || load == 0 {
            return None;
        }
        let threshold = u64::from(self.config.tick_hz) * 1_000_000;
        let work = (u64::from(load) * threshold).div_ceil(rate);
        Some((work, load, rate))
    }

    /// Price every candidate's own path with the same worker's clock.
    fn trip_walk(
        &self,
        unit: &crate::GameUnit,
        dropoff: aoe_core::TileRect,
    ) -> impl Fn(TileCoord) -> u64 {
        let leg = self.trip_leg(unit);
        move |from| {
            // The nearest receiving tile lies on the ring outside the building.
            let door = TileCoord::new(
                from.x.clamp(dropoff.min.x - 1, dropoff.max.x),
                from.y.clamp(dropoff.min.y - 1, dropoff.max.y),
            );
            2 * leg(from, door)
        }
    }
}

#[path = "walking.rs"]
mod walking;
