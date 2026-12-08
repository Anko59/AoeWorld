//! A lone mover no screen shows, with nothing to fight near, rides its route
//! (#978 4.3, slice 4b): it sits out the movement phase and every `RIDE_TICKS`
//! it is moved along its legs by the time that passed, with no proposal, sweep
//! or step check. Its legs came from the route planner, clear of terrain and
//! buildings; a ride stops on a tile that is no longer passable. It walks its
//! last leg on the stride tier, so arriving is unchanged. A rider is checked
//! every tick and anything that changes its order or what it may do ends the
//! ride. Not saved: after a load a mover starts riding again on its turn.
use super::*;
use crate::game_path::segment_length;
use crate::game_world::{facing_for, interpolate};

/// Reference ticks between two moves of a rider.
pub(crate) const RIDE_TICKS: u64 = 16;

/// The movers riding, by unit, and the parked movers asleep until a tick.
/// Derived, never hashed or saved: a restore reissues every order.
#[derive(Debug, Default)]
pub(crate) struct Rides(
    std::collections::BTreeMap<EntityId, Ride>,
    std::collections::BTreeMap<u64, Vec<EntityId>>,
    crate::game_world::IdSet,
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Ride {
    /// The tick from which the movement is owed.
    since: u64,
    /// The tick it is moved.
    wake: u64,
    /// The order it rides, and the leg it was on when the ride began or the
    /// unit was last moved: anything else ends the ride.
    destination: WorldPosition,
    leg: (WorldPosition, WorldPosition),
}

impl Rides {
    /// A unit leaving the map leaves its ride.
    pub(crate) fn forget(&mut self, id: EntityId) {
        self.0.remove(&id);
    }

    /// A parked mover leaves the movers until `wake` (#1524 W1): the pass
    /// that re-parked every mover every tick cost about 11 ms at 180k units.
    pub(crate) fn sleep(&mut self, id: EntityId, wake: u64) {
        self.1.entry(wake).or_default().push(id);
        self.2.insert(id);
    }

    /// Appends the movers due by `tick`; true when there were any.
    pub(crate) fn wake_due(&mut self, tick: u64, movers: &mut Vec<EntityId>) -> bool {
        // A sleeper an order woke early moves now: its entries are stale.
        for &id in movers.iter() {
            self.2.remove(id);
        }
        let later = self.1.split_off(&(tick + 1));
        let due = std::mem::replace(&mut self.1, later);
        let mut woke = false;
        for id in due.into_values().flatten() {
            if self.2.remove(id) {
                movers.push(id);
                woke = true;
            }
        }
        woke
    }

    /// The tick a riding mover is next moved.
    pub(crate) fn wake_of(&self, id: EntityId) -> Option<u64> {
        self.0.get(&id).map(|ride| ride.wake)
    }

    /// Parked movers asleep, who are still on their way, each counted once.
    pub(crate) fn sleeping(&self) -> usize {
        self.2.len()
    }

    #[cfg(test)]
    pub(crate) fn riding(&self, id: EntityId) -> bool {
        self.0.contains_key(&id)
    }
}

impl GameWorld {
    /// True when the mover at `index` rides this tick instead of stepping.
    pub(crate) fn ride(&mut self, index: usize, changed: &mut Vec<EntityId>) -> bool {
        let now = self.tick.0;
        let id = self.units[index].state.id;
        if let Some(&ride) = self.rides.0.get(&id) {
            // Checked every tick: an order, a stop, a view or something to
            // fight ends the ride at once, before any credit is applied.
            let same = self.units[index].order.is_some_and(|o| {
                o.destination == ride.destination && (o.origin, o.waypoint) == ride.leg
            });
            if !same || self.units[index].formation.is_some() || !self.unseen_bystander(index) {
                self.rides.0.remove(&id);
                return false;
            }
            if now < ride.wake {
                return true;
            }
            self.rides.0.remove(&id);
            if !self.advance_ride(index, ride, changed) {
                return false;
            }
        }
        let Some(order) = self.units[index].order.filter(|_| self.rides(index)) else {
            return false;
        };
        let ride = Ride {
            since: now,
            wake: now + self.config.ticks(RIDE_TICKS),
            destination: order.destination,
            leg: (order.origin, order.waypoint),
        };
        self.rides.0.insert(id, ride);
        true
    }

    /// Lone, unwatched, nothing to fight near, and a leg before its last. A
    /// planner planning further ahead may stay: the last known leg, where the
    /// planner extends the route, is always stepped.
    fn rides(&self, index: usize) -> bool {
        let stored = &self.units[index];
        stored.formation.is_none()
            && !stored.route.is_empty()
            && stored.obstruction.is_none()
            && !stored.state.planning
            && !stored.state.kind.is_naval()
            && stored.order.is_some_and(|o| o.travelled < o.segment_length)
            && self.unseen_bystander(index)
    }

    /// Moves the rider along its legs by the ticks since `ride.since`, up to
    /// the start of its last leg. False when it does not move (another order,
    /// or a blocked tile): it then steps on the ordinary path.
    fn advance_ride(&mut self, index: usize, ride: Ride, changed: &mut Vec<EntityId>) -> bool {
        let stored = &self.units[index];
        let Some(mut order) = stored.order else {
            return false;
        };
        let unit = stored.state;
        let own = self.movement_speed(unit.kind, unit.player);
        let (speed, denominator) = self.road_speed(unit.kind, unit.position, own);
        // Never more than one ride's worth: a ride left behind by a path this
        // check does not see cannot credit idle ticks (review P1 on #1005).
        let elapsed = self
            .tick
            .0
            .saturating_sub(ride.since)
            .min(ride.wake - ride.since);
        let mut credit = u128::from(order.speed_carry) + u128::from(speed) * u128::from(elapsed);
        let (mut popped, mut facing) = (0, unit.facing);
        loop {
            let remaining = order.segment_length.saturating_sub(order.travelled);
            let step = u128::from(remaining).min(credit / u128::from(denominator)) as u32;
            order.travelled += step;
            credit -= u128::from(step) * u128::from(denominator);
            if order.travelled < order.segment_length {
                break;
            }
            // At a waypoint: the last leg is walked, not ridden.
            let Some(&next) = stored.route.get(popped) else {
                break;
            };
            popped += 1;
            let dx = i64::from(next.x) - i64::from(order.waypoint.x);
            let dy = i64::from(next.y) - i64::from(order.waypoint.y);
            facing = facing_for(dx, dy, facing);
            order = MovementOrder {
                origin: order.waypoint,
                waypoint: next,
                segment_length: segment_length(dx, dy),
                travelled: 0,
                ..order
            };
            if popped == stored.route.len() {
                break;
            }
        }
        // What is left carries into the stepped last leg, at most two ticks'
        // worth so its first step stays on the parallel path.
        order.speed_carry = credit.min(2 * u128::from(speed)) as u64;
        let position = if order.travelled >= order.segment_length {
            order.waypoint
        } else {
            interpolate(order, order.travelled)
        };
        let (previous_tile, tile) = (unit.position.tile_floor(), position.tile_floor());
        // The legs are clear, but a ridden point between two waypoints is
        // only proven by its own tile and the body around it.
        if !self.tile_passable(tile) || !self.body_position_clear(unit.kind, position) {
            return false;
        }
        let stored = &mut self.units[index];
        stored.route.drain(..popped);
        stored.order = Some(order);
        stored.state.previous_position = unit.position;
        stored.state.position = position;
        stored.state.facing = facing;
        let after = stored.state;
        self.track_unit_step(unit.id, previous_tile, &after);
        let bucket = ChunkCoord::from_position(position);
        if self.units[index].bucket != bucket {
            self.move_bucket(index, bucket);
        }
        if previous_tile != tile {
            self.update_unit_vision(unit.id);
        }
        changed.push(unit.id);
        true
    }
}
