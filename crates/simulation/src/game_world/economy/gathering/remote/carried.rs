//! A mate can empty the tree a trip is working. The work the trip had done is
//! kept in the job's work credits and counts at the next tree. No wood is kept:
//! only what a later load takes out of a tree is banked.
use super::*;

impl GameWorld {
    /// Keep work on a spent tree as credit. When a viewer interrupts a
    /// live trip, instead draw the earned pieces from the source now. The
    /// ordinary walk will deliver them, without a second bank at the deadline.
    pub(super) fn carry_trip_work(
        &mut self,
        id: EntityId,
        index: usize,
        trip: &RemoteTrip,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
        changed: &mut Vec<EntityId>,
    ) {
        let Some(task) = self.economy.gatherers.get(&id) else {
            return;
        };
        let Some(left) = self.task_remaining(task) else {
            return;
        };
        let unit = self.units[index].state;
        if left == 0 {
            if task.farm.is_some() || task.fish.is_some() {
                return;
            }
        } else if self.units[index].order.is_some()
            || unit.player != trip.unit.player
            || unit.kind != trip.unit.kind
            || unit.carried != trip.unit.carried
            || !(self.watched_tile(unit.position.tile_floor()) || self.watched_tile(task.tile))
        {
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
        if left > 0 && done == 0 {
            return;
        }
        let carried = trip.unit.carried.map_or(0, |cargo| cargo.amount);
        let wanted = trip.load.saturating_sub(carried).saturating_sub(trip.short);
        let most = u64::from(wanted) * u64::from(self.config.tick_hz) * 1_000_000;
        let credits = (task.credits + done * trip.rate).min(most);
        if left > 0 {
            let threshold = u64::from(self.config.tick_hz) * 1_000_000;
            let pieces = (credits / threshold) as u16;
            let kind = task.kind;
            let target = task.target();
            let source = task.gather_source(unit.kind);
            let (gained, remaining) = if pieces == 0 {
                (0, left)
            } else {
                let Some(taken) = self.harvest(unit.player, source, target, left, pieces, sink)
                else {
                    return;
                };
                taken
            };
            if gained > 0 {
                self.units[index].state.carried = Some(CarriedResource {
                    kind,
                    amount: carried + gained,
                });
                changed.push(id);
            }
            self.economy.gatherers.update_progress(&id, |task| {
                // As on a timed delivery, the next tree owes the unused work.
                task.credits = if remaining == 0 && task.farm.is_none() && task.fish.is_none() {
                    credits - u64::from(gained) * threshold
                } else {
                    credits % threshold
                };
                if gained > 0 && (remaining == 0 || gained == wanted) {
                    task.phase = GatherPhase::WaitingDropoff;
                    task.retry_tick = 0;
                }
            });
            return;
        }
        self.economy
            .gatherers
            .update_progress(&id, |task| task.credits = credits);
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
