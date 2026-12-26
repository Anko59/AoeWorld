//! Save and restore unfinished trips with their delivery deadlines.
use super::{EntityId, GameWorld};
use crate::game_world::snapshot::{SavedWork, TimedLoad};

impl GameWorld {
    pub(crate) fn snapshot_work(&self, id: EntityId, site: (u64, Option<EntityId>)) -> SavedWork {
        if let Some(task) = self.economy.gatherers.get(&id)
            && let Some(trip) = &task.remote
            && let Some(&index) = self.lookup.get(&id)
            && self.trip_holds(index, task, trip)
        {
            let load = Box::new(TimedLoad {
                site,
                due: trip.due,
                dropoff: trip.dropoff,
                first: trip.first_delivery,
            });
            return if trip.short == 0 {
                SavedWork::InTransit(load)
            } else {
                SavedWork::ShortLoad(load, trip.short)
            };
        }
        SavedWork::Assigned(site)
    }

    /// The ordinary restore path has already verified the work site and
    /// reserved a place. Keep only the deadline of a matching assignment.
    /// No cargo, stock, tech, speed or period is trusted from this record.
    pub(crate) fn resume_timed_load(&mut self, id: EntityId, load: &TimedLoad) -> bool {
        let Some(mut trip) = self.economy.gatherers.get(&id).and_then(|task| task.remote) else {
            return false;
        };
        if trip.dropoff != load.dropoff || trip.unit.id != id {
            return false;
        }
        let was = trip.visit();
        let now = self.tick.0;
        // A later load can still be on its way out of the depot, while
        // the reissued order starts at this worker's parked position.
        let latest = trip.due.max(now.saturating_add(trip.period));
        trip.due = load.due.min(latest).max(now.saturating_add(1));
        trip.arrives = trip.arrives.map(|at| at.min(trip.due));
        // The stored approach may be different from the reissued order.
        let outward = trip.walk - trip.walk / 2;
        if trip.first_delivery != load.first {
            if load.first {
                trip.current_period = trip.current_period.saturating_sub(outward);
            } else {
                trip.current_period = (trip.current_period + outward).min(trip.period);
            }
        }
        trip.first_delivery = load.first;
        self.economy
            .gatherers
            .update_progress(&id, |task| task.remote = Some(trip));
        self.economy.gatherers.retime_doze(id, was, trip.visit());
        true
    }
}
