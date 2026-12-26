//! Where an unwatched gatherer's body is (#2529). Its walk to work is timed,
//! not walked: until the time is up it waits where it was sent from, then it
//! is set down at its mine, field or trees. Nothing it earns depends on it;
//! whoever looks finds workers at real work, and a person's view sends them
//! walking from there.
use super::*;
use crate::game_world::movement_step::slots::within_work_reach;
use aoe_core::{ChunkCoord, WorldPosition};

impl RemoteTrip {
    /// The next tick this trip has something to do.
    pub(crate) fn visit(&self) -> u64 {
        self.arrives.unwrap_or(self.due)
    }
}

fn stands_at_work(unit: &crate::GameUnit, task: &GatherTask) -> bool {
    if task.farm.is_some() {
        let at = unit.position.tile_floor();
        return at.x.abs_diff(task.tile.x) <= 1 && at.y.abs_diff(task.tile.y) <= 1;
    }
    within_work_reach(unit.kind, unit.position, task.tile)
}

impl GameWorld {
    /// Ticks until the body of the worker at `index` is at its site, `to`;
    /// None when it stands there. `timed` is what is left of the way its trip
    /// paid for; one that banked its load on the way home has the way back.
    pub(super) fn way_to_work(&self, index: usize, to: TileCoord, timed: u64) -> Option<u64> {
        let unit = &self.units[index].state;
        let task = self.economy.gatherers.get(&unit.id)?;
        if stands_at_work(unit, task) {
            return None;
        }
        if timed > 0 {
            return Some(timed);
        }
        let from = unit.position.tile_floor();
        let tiles = from.x.abs_diff(to.x).max(from.y.abs_diff(to.y));
        Some(self.office_walk_ticks(unit, u64::from(tiles)))
    }

    /// Whether `id` works its site for its share of the time (`ParkedSpots`):
    /// that share, not its body, says what room it leaves for others.
    pub(super) fn shares_a_spot(&self, id: EntityId) -> bool {
        let task = self.economy.gatherers.get(&id);
        task.is_some_and(|task| task.remote.is_some() && task.office_spot.is_some())
    }

    /// The walk is over: the worker of `trip` stands at its site from now on.
    /// On a site with no clear place left it stands on the spot it shares.
    pub(super) fn arrive_at_work(
        &mut self,
        id: EntityId,
        trip: &mut RemoteTrip,
        changed: &mut Vec<EntityId>,
    ) {
        trip.arrives = None;
        let (Some(&index), Some(task)) = (self.lookup.get(&id), self.economy.gatherers.get(&id))
        else {
            return;
        };
        let (at_work, tile) = (self.working_task(task), task.tile);
        let own = match task.office_spot {
            Some((spot, _)) => Some(spot),
            None if task.farm.is_some() => WorldPosition::from_tile_center(tile).ok(),
            None => None,
        };
        let kind = trip.unit.kind;
        let points = self.static_work_positions(kind, tile);
        let spot = own
            .into_iter()
            .chain(points.inner.iter().copied())
            .find(|&at| {
                self.body_position_clear(kind, at) && !self.position_occupied(index, at, true)
            })
            .or(own);
        if let Some(spot) = spot {
            self.set_down(index, spot);
            self.route_metrics.arrived_workers += 1;
            self.economy
                .gatherers
                .update_progress(&id, |task| task.work_position = Some(spot));
        }
        self.units[index].state.task = at_work;
        trip.unit = self.units[index].state;
        changed.push(id);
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
