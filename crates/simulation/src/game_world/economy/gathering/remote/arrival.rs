//! Where an unwatched gatherer's body is (#2529). Its walk to work is timed,
//! not walked: until the time is up it waits where it was sent from, then it
//! is set down at its mine, field or trees. Nothing it earns depends on it;
//! whoever looks finds workers at real work, and a person's view sends them
//! walking from there.
use super::*;
use aoe_core::{ChunkCoord, WorldPosition};

impl RemoteTrip {
    /// Time left after arrival: work and the homeward half of the haul.
    /// The first delivery excludes the separately charged approach.
    pub(super) fn arrival_tick(&self, now: u64) -> u64 {
        let outward = if self.first_delivery {
            0
        } else {
            self.walk - self.walk / 2
        };
        self.due
            .saturating_sub(self.current_period.saturating_sub(outward))
            .max(now + 1)
            .min(self.due)
    }

    /// The next tick this trip has something to do.
    pub(crate) fn visit(&self) -> u64 {
        self.arrives.unwrap_or(self.due)
    }
}

impl GameWorld {
    /// The order has already priced the walk. A worker standing at its
    /// job stays there through later trips, even while a load is banked.
    pub(super) fn stands_at_work(&self, index: usize) -> bool {
        let unit = &self.units[index].state;
        let task = &self.economy.gatherers[&unit.id];
        match task.farm {
            Some(farm) => self
                .farm_work_tiles(farm, task.tile)
                .contains(unit.position.tile_floor()),
            None => self.at_work_position(unit.id, task.tile),
        }
    }

    /// Whether `id` works its site for its share of the time (`ParkedSpots`):
    /// that share, not its body, says what room it leaves for others.
    pub(super) fn shares_a_spot(&self, id: EntityId) -> bool {
        let task = self.economy.gatherers.get(&id);
        task.is_some_and(|task| task.remote.is_some() && task.office_spot.is_some())
    }

    /// The walk is over: the worker of `trip` stands at its site from now on,
    /// facing its work. False when its reserved place there is gone.
    pub(super) fn arrive_at_work(
        &mut self,
        id: EntityId,
        trip: &mut RemoteTrip,
        changed: &mut Vec<EntityId>,
    ) -> bool {
        trip.arrives = None;
        let (Some(&index), Some(task)) = (self.lookup.get(&id), self.economy.gatherers.get(&id))
        else {
            return false;
        };
        let (at_work, tile) = (self.working_task(task), task.tile);
        let own = match task.office_spot {
            Some((spot, _)) => Some(spot),
            None if task.farm.is_some() => WorldPosition::from_tile_center(tile).ok(),
            None => None,
        };
        let kind = trip.unit.kind;
        // The reservation predates the trip. A foundation can now occupy
        // that very tile, even if the body clears its neighbours.
        // A different side can be unreachable or have a different haul.
        // Leave the timed trip and approach again if this spot was lost.
        let Some(spot) = own else {
            // No place was reserved at the site: the trip runs on and the
            // body waits where it is, rather than pay for the load twice.
            return true;
        };
        if !self.interaction_static_clear(kind, spot) {
            return false;
        }
        self.set_down(index, spot);
        self.route_metrics.arrived_workers += 1;
        self.economy
            .gatherers
            .update_progress(&id, |task| task.work_position = Some(spot));
        self.index_destination(id);
        self.units[index].state.face_tile(tile);
        self.units[index].state.task = at_work;
        trip.unit = self.units[index].state;
        changed.push(id);
        true
    }

    /// Puts the unit at `index` on `spot` without a walk: its position,
    /// spatial index, chunk bucket and vision follow.
    pub(in crate::game_world) fn set_down(&mut self, index: usize, spot: WorldPosition) {
        let previous = self.units[index].state.position.tile_floor();
        let stored = &mut self.units[index];
        stored.state.previous_position = spot;
        stored.state.position = spot;
        let after = stored.state;
        self.track_unit_step(after.id, previous, &after);
        let bucket = ChunkCoord::from_position(spot);
        if self.units[index].bucket != bucket {
            self.move_bucket(index, bucket);
        }
        if previous != spot.tile_floor() {
            self.update_unit_vision(after.id);
        }
    }
}
