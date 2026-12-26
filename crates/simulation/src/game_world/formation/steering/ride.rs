//! A lone mover no screen shows, with nothing to fight near, rides its route
//! (#978 4.3, slice 4b). On wake or interruption, move it by the time
//! elapsed along the legs the planner cleared. Check the landing and walk
//! the last tile on the stride tier. After a load, a mover starts riding
//! again on its turn.
use super::*;
use crate::game_path::segment_length;
use crate::game_world::IdMap;
use crate::game_world::economy::{road_cost, road_pace};
use crate::game_world::{facing_for, interpolate};

/// Reference ticks between two moves of a rider.
pub(crate) const RIDE_TICKS: u64 = 16;
/// The longest a rider goes unmoved, in reference ticks: five seconds.
const LONG_RIDE_TICKS: u64 = 100;
/// A fighter further than this from its target travels like any walker.
const FAR_TILES: i64 = 12;

/// The movers riding, by unit. Derived, never hashed or saved.
#[derive(Debug, Default)]
pub(crate) struct Rides(IdMap<Ride>);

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
    pub(crate) fn storage_bytes(&self) -> usize {
        self.0.storage_bytes()
    }

    pub(super) fn any(&self) -> bool {
        !self.0.is_empty()
    }

    /// A unit leaving the map leaves its ride.
    pub(crate) fn forget(&mut self, id: EntityId) {
        self.0.remove(&id);
    }

    pub(crate) fn under_way(&self, id: EntityId) -> bool {
        self.0.contains_key(&id)
    }

    /// The tick a riding mover is next moved.
    pub(crate) fn wake_of(&self, id: EntityId) -> Option<u64> {
        self.0.get(&id).map(|ride| ride.wake)
    }

    /// The tick the ride of `id` was last moved, if it rides. A ride begun
    /// before this tick's movement phase counts from the tick before.
    pub(crate) fn since(&self, id: EntityId) -> Option<u64> {
        self.0.get(&id).map(|ride| ride.since + 1)
    }

    #[cfg(test)]
    pub(crate) fn riding(&self, id: EntityId) -> bool {
        self.0.contains_key(&id)
    }
}

impl GameWorld {
    /// Settle the old route before choosing an origin for a new one.
    /// Mutable unit access journals this movement even between ticks.
    pub(crate) fn interrupt_ride(&mut self, index: usize) -> bool {
        let id = self.units[index].state.id;
        let Some(ride) = self.rides.0.remove(&id) else {
            return false;
        };
        if !self.same_ride(index, ride) {
            return false;
        }
        self.agenda
            .cancel(crate::game_world::agenda::Phase::Mover, id);
        self.active_movers.insert(id);
        self.tick.0 > ride.since && self.advance_ride(index, ride)
    }

    fn same_ride(&self, index: usize, ride: Ride) -> bool {
        let stored = &self.units[index];
        stored.formation.is_none()
            && stored.state.hp > 0
            && !self.embarked(stored.state.id)
            && stored.order.is_some_and(|o| {
                o.destination == ride.destination && (o.origin, o.waypoint) == ride.leg
            })
    }

    /// True when the mover at `index` rides this tick instead of stepping.
    pub(crate) fn ride(&mut self, index: usize, changed: &mut Vec<EntityId>) -> bool {
        let now = self.tick.0;
        let id = self.units[index].state.id;
        if let Some(&ride) = self.rides.0.get(&id) {
            if !self.same_ride(index, ride) {
                self.rides.0.remove(&id);
                return false;
            }
            if now < ride.wake && self.unseen_traveller(index) {
                return true;
            }
            self.rides.0.remove(&id);
            if !self.advance_ride(index, ride) {
                return false;
            }
            changed.push(id);
        }
        let Some(order) = self.units[index].order.filter(|_| self.rides(index)) else {
            return false;
        };
        let ride = Ride {
            since: now,
            wake: now + self.ride_turn(index, &order),
            destination: order.destination,
            leg: (order.origin, order.waypoint),
        };
        self.rides.0.insert(id, ride);
        true
    }

    /// A lone walker nobody sees: it fights nothing, or what it is after is
    /// still far off. A person's combatants keep their tactical steps.
    fn unseen_traveller(&self, index: usize) -> bool {
        if self.vision.human_seats.is_empty() {
            return false;
        }
        let u = &self.units[index].state;
        // A camera at the worksite wakes the whole trip. Keep the walk
        // on the ordinary stride even when the worker is still far away.
        if self.watched_tile(u.position.tile_floor())
            || self.embarked(u.id)
            || (self.vision.human_seats.contains(&u.player)
                && (u.attack_target.is_some() || self.combat.chased.contains(u.id)))
            || (u.kind == crate::UnitKind::Villager
                && self
                    .gather_tile(u.id)
                    .is_some_and(|tile| self.watched_tile(tile)))
        {
            return false;
        }
        match self.combat.attackers.get(&u.id) {
            None => u.attack_target.is_none(),
            Some(a) => {
                let near = FAR_TILES * i64::from(aoe_core::FIXED_SUBUNITS_PER_TILE);
                self.attack_goal(a.target, u.player)
                    .is_some_and(|goal| goal.distance_squared(u.position) > near * near)
            }
        }
    }

    /// Ticks until a rider is moved next: when it gets near the end of its
    /// route (or, chasing, half way to its target), at most `LONG_RIDE_TICKS`.
    fn ride_turn(&self, index: usize, order: &MovementOrder) -> u64 {
        let u = &self.units[index].state;
        let (speed, per) = self.movement_speed(u.kind, u.player);
        let left = i64::from(order.segment_length.saturating_sub(order.travelled));
        let mut left = self.road_time(u.kind, order.waypoint, left);
        let mut at = order.waypoint;
        // Start a leg on the ordinary clock. Banking five seconds before
        // the first step leaves the origin occupied and hides the departure.
        let turn = if order.travelled == 0 {
            RIDE_TICKS
        } else {
            LONG_RIDE_TICKS
        };
        let limit = self.config.ticks(turn);
        // Beyond the next ride even a longer route yields the same wake.
        let distance = u128::from(speed) * u128::from(limit);
        for &next in &self.units[index].route {
            if left as u128 * u128::from(per) >= distance {
                break;
            }
            left += self.road_time(u.kind, next, super::path::distance(at, next));
            at = next;
        }
        if let Some(a) = self.combat.attackers.get(&u.id)
            && let Some(goal) = self.attack_goal(a.target, u.player)
        {
            left = left.min(goal.distance_squared(u.position).isqrt() / 2);
        }
        let ticks = (u128::from(left.max(0) as u64) * u128::from(per) / u128::from(speed.max(1)))
            .min(u128::from(u64::MAX)) as u64;
        ticks.clamp(self.config.ticks(RIDE_TICKS / 2).max(1), limit)
    }

    /// The distance to count for a leg to `next`: less when a road carries it.
    fn road_time(&self, kind: crate::UnitKind, next: WorldPosition, length: i64) -> i64 {
        if self.on_road(kind, next) {
            road_cost(length.max(0) as u64) as i64
        } else {
            length
        }
    }

    /// Lone, unwatched, nothing to fight near, and a leg before its last. A
    /// planner planning further ahead may stay: the last known leg, where the
    /// planner extends the route, is always stepped.
    pub(super) fn rides(&self, index: usize) -> bool {
        let stored = &self.units[index];
        stored.formation.is_none()
            && (!stored.route.is_empty()
                || stored
                    .order
                    .is_some_and(|o| o.segment_length.saturating_sub(o.travelled) > 2 * 1024))
            && stored.obstruction.is_none()
            && !stored.state.planning
            && !stored.state.kind.is_naval()
            && stored.order.is_some_and(|o| o.travelled < o.segment_length)
            && self.unseen_traveller(index)
    }

    /// Moves the rider along its legs by the ticks since `ride.since`, up to
    /// the start of its last tile. False when it does not move (another order,
    /// or a blocked tile): it then steps on the ordinary path.
    fn advance_ride(&mut self, index: usize, ride: Ride) -> bool {
        self.passes
            .record(crate::game_world::Pass::LoneRideVisits, 1);
        let stored = &self.units[index];
        let Some(mut order) = stored.order else {
            return false;
        };
        let unit = stored.state;
        let (speed, denominator) = self.movement_speed(unit.kind, unit.player);
        let roads = !self.economy.roads.is_empty();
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
            let mut remaining = order.segment_length.saturating_sub(order.travelled);
            if popped == stored.route.len() {
                // The last tile of the way is walked, so arriving is unchanged.
                remaining = remaining.saturating_sub(1024);
            }
            // Each tile is paid at its own pace, as a stepping walker pays.
            if roads && remaining > 0 {
                let on = self.on_road(unit.kind, interpolate(order, order.travelled));
                let (pace, per) = road_pace((speed, denominator), on);
                // The credit was earned at the walker's own speed.
                let afford =
                    credit * u128::from(pace) / (u128::from(speed.max(1)) * u128::from(per));
                let step = u128::from(remaining.min(1024)).min(afford) as u32;
                if step == 0 {
                    break;
                }
                order.travelled += step;
                let paid = (u128::from(step) * u128::from(per) * u128::from(speed))
                    .div_ceil(u128::from(pace.max(1)));
                credit = credit.saturating_sub(paid);
                if step < remaining {
                    continue;
                }
            }
            let remaining = if roads { 0 } else { remaining };
            let step = u128::from(remaining).min(credit / u128::from(denominator)) as u32;
            order.travelled += step;
            credit -= u128::from(step) * u128::from(denominator);
            if order.travelled < order.segment_length {
                break;
            }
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
        if let Some(ahead) = &mut stored.lookahead_work {
            let walked = stored
                .order
                .iter()
                .map(|order| order.waypoint)
                .chain(stored.route.iter().copied())
                .take(popped);
            for waypoint in walked {
                ahead.walk(waypoint.tile_floor());
            }
            if position == order.waypoint {
                ahead.walk(position.tile_floor());
            }
        }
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
        true
    }
}

#[cfg(test)]
mod tests;
