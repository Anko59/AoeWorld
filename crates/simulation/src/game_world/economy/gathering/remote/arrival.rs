//! Where a person finds the workers nobody watched (#2529). On trips a body
//! stays where it was sent from and holds only a share of its place at the
//! work (`ParkedSpots`), so it stands in nobody's way there. The moment
//! somebody looks, it takes that place, or the clear ground next to it when
//! another worker who shares the place was first, and the share ends.
use super::*;

impl GameWorld {
    /// Sets the worker of an interrupted `trip` down at its work, unless it
    /// is still on its way there: then it walks on from where it stands.
    pub(super) fn stand_at_work(
        &mut self,
        id: EntityId,
        index: usize,
        trip: &RemoteTrip,
        changed: &mut Vec<EntityId>,
    ) {
        let Some(task) = self.economy.gatherers.get(&id) else {
            return;
        };
        let tile = self.units[index].state.position.tile_floor();
        let there = match task.farm {
            Some(farm) => self.farm_work_tiles(farm, task.tile).contains(tile),
            None => self.at_work_position(id, task.tile),
        };
        if there
            || self.units[index].order.is_some()
            || self.tick.0 + trip.current_period < trip.due
            || !(self.watched_tile(tile) || self.watched_tile(task.tile))
        {
            return;
        }
        let place = if task.farm.is_some() {
            aoe_core::WorldPosition::from_tile_center(task.tile).ok()
        } else {
            task.office_spot.map(|(at, _)| at).or(task.work_position)
        };
        let share = task.office_spot;
        if !place.is_some_and(|at| self.office_set_down(index, at)) {
            return;
        }
        let at = self.units[index].state.position;
        self.economy.gatherers.parked.replace(share, None);
        self.economy.gatherers.update_progress(&id, |task| {
            task.office_spot = None;
            task.work_position = Some(at);
        });
        self.index_destination(id);
        self.route_metrics.arrived_workers += 1;
        changed.push(id);
    }
}
