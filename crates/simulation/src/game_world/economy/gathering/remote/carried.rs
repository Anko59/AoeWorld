//! A mate can empty the tree a trip is working. The work the trip had done is
//! kept in the job's work credits and counts at the next tree. No wood is kept:
//! only what a later load takes out of a tree is banked.
use super::*;

impl GameWorld {
    /// Credits the work of `trip`, which is ending, if its node has run out.
    pub(super) fn carry_trip_work(&mut self, id: EntityId, index: usize, trip: &RemoteTrip) {
        let Some(task) = self.economy.gatherers.get(&id) else {
            return;
        };
        if task.farm.is_some() || task.fish.is_some() || self.task_remaining(task) != Some(0) {
            return;
        }
        // The work sits between the walk out and the walk home. A first
        // delivery has its walk out charged before the trip's own period.
        let haul = if trip.first_delivery {
            trip.walk / 2
        } else {
            trip.walk
        };
        let outward = haul - trip.walk / 2;
        let elapsed = (self.tick.0 + trip.current_period).saturating_sub(trip.due);
        let done = elapsed
            .saturating_sub(outward)
            .min(trip.current_period.saturating_sub(haul));
        let carried = trip.unit.carried.map_or(0, |cargo| cargo.amount);
        let wanted = trip.load.saturating_sub(carried).saturating_sub(trip.short);
        let most = u64::from(wanted) * u64::from(self.config.tick_hz) * 1_000_000;
        let credits = task.credits + done * self.gather_tick_rate(index, task);
        self.economy
            .gatherers
            .update_progress(&id, |task| task.credits = credits.min(most));
    }

    /// Sets the job's work credits to `pieces` of work already done.
    pub(super) fn set_trip_work(&mut self, id: EntityId, pieces: u16) {
        let credits = u64::from(pieces) * u64::from(self.config.tick_hz) * 1_000_000;
        self.economy
            .gatherers
            .update_progress(&id, |task| task.credits = credits);
    }

    /// The ticks of work a trip need not do, at the job's gather rate.
    pub(super) fn carried_ticks(&self, index: usize, task: &GatherTask) -> u64 {
        task.credits / self.gather_tick_rate(index, task).max(1)
    }
}
