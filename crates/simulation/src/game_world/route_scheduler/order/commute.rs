//! Distant AI workers reserve an arrival with a trip time. Their departure
//! body stays live until then, like parked gatherers. A blocked landing,
//! danger or human view switches back to physical navigation.
use crate::game_world::agenda::Phase;
use crate::game_world::interpolate;
use crate::{GameUnit, GameWorld, MovementOrder, UnitKind};
use aoe_core::{ChunkCoord, EntityId, TileRect, WorldPosition};
use aoe_map::LandBucket;

/// The longest trip, in tiles, timed instead of walked.
const LONGEST_TRIP_TILES: u64 = 64;
/// The slowest measured pace (`WalkPace`) over the one a loaded game starts with.
const SLOWEST_PACE: u64 = 8;

/// A booked trip and its walker as they were before an order ended it.
pub(crate) struct BookedTrip {
    due: u64,
    to: WorldPosition,
    unit: GameUnit,
    order: Option<MovementOrder>,
}

impl GameWorld {
    /// Gives a loaded villager back the trip it was saved on: the way already
    /// walked counts, whatever the reissued job made of it, also when the trip
    /// ends early (`interrupt_commute`). A gatherer that chose another spot
    /// keeps that choice, which its task holds too.
    pub(crate) fn restore_commute(
        &mut self,
        id: EntityId,
        (start, due): (u64, u64),
        to: WorldPosition,
    ) {
        let Some(&index) = self.lookup.get(&id) else {
            return;
        };
        let same = self.units[index].order.is_some_and(|o| o.destination == to);
        if !same && self.economy.gatherers.contains_key(&id)
            || !self.quiet_commute(index, to)
            || self.issue_commute(id, to).is_err()
        {
            return;
        }
        let now = self.tick.0;
        let unit = self.units[index].state;
        let longest = self.office_walk_ticks(&unit, LONGEST_TRIP_TILES) * SLOWEST_PACE;
        if let Some(trip) = self.economy.commuting.get_mut(&id) {
            trip.0 = due.clamp(now + 1, now + longest.max(1));
            self.units[index].planning_since = start.min(now);
        }
    }

    fn quiet_commute(&self, index: usize, to: WorldPosition) -> bool {
        let unit = &self.units[index].state;
        if unit.kind != UnitKind::Villager
            || unit.hp == 0
            || self.vision.human_seats.is_empty()
            || self.vision.human_seats.contains(&unit.player)
            || unit.attack_target.is_some()
            || self.units[index].formation.is_some()
            || self.embarked(unit.id)
        {
            return false;
        }
        !self.commute_is_visible(unit.position, to) && self.commute_ground(index, to)
    }

    fn commute_is_visible(&self, origin: WorldPosition, to: WorldPosition) -> bool {
        let a = origin.tile_floor();
        let b = to.tile_floor();
        let area = TileRect::from_xywh(
            a.x.min(b.x),
            a.y.min(b.y),
            (a.x - b.x).abs() + 1,
            (a.y - b.y).abs() + 1,
        );
        self.watched_rect(area)
    }

    pub(crate) fn reveal_commutes(&mut self) {
        for (&id, &(_, to)) in &self.economy.commuting {
            if self
                .unit(id)
                .is_some_and(|u| self.commute_is_visible(u.position, to))
            {
                self.active_movers.insert(id);
            }
        }
    }

    fn commute_ground(&self, index: usize, to: WorldPosition) -> bool {
        let unit = &self.units[index].state;
        let a = unit.position.tile_floor();
        let b = to.tile_floor();
        if !self.body_position_clear(unit.kind, to) {
            return false;
        }
        if !self.has_route_navigation() {
            return self.interaction_line_clear(unit.kind, unit.position, to);
        }
        // A long way round is walked: its length is not the line's.
        LandBucket::for_radius(unit.kind.collision_radius()).is_some_and(|bucket| {
            self.land_reachable_bounded(unit.player, bucket, a, b)
                .is_ok_and(|way| way.is_reachable())
        })
    }

    pub(super) fn arrival_tick(&self, index: usize, to: WorldPosition) -> Option<u64> {
        if self.economy.no_trips {
            return None;
        }
        let unit = &self.units[index].state;
        let dx = i64::from(unit.position.x) - i64::from(to.x);
        let dy = i64::from(unit.position.y) - i64::from(to.y);
        let length = u64::from(crate::game_path::segment_length(dx, dy));
        let tiles = length.div_ceil(1024);
        if !(2..=LONGEST_TRIP_TILES).contains(&tiles) || !self.quiet_commute(index, to) {
            return None;
        }
        // The seat's pace holds the detours of its gatherers. A way with
        // nothing in it has none, and is as long as it is, not whole tiles.
        let walk = if self.interaction_line_clear(unit.kind, unit.position, to) {
            let (subunits, ticks) = self.movement_speed(unit.kind, unit.player);
            (length * ticks).div_ceil(subunits.max(1))
        } else {
            self.office_walk_ticks(unit, tiles)
        };
        Some(self.tick.0 + walk.max(1))
    }

    pub(crate) fn advance_commute(&mut self, id: EntityId, changed: &mut Vec<EntityId>) -> bool {
        let Some(&(due, to)) = self.economy.commuting.get(&id) else {
            return false;
        };
        let Some(&index) = self.lookup.get(&id) else {
            self.economy.commuting.remove(&id);
            return false;
        };
        let actor = &self.units[index];
        let u = actor.state;
        if actor.order.is_none_or(|o| o.destination != to) || actor.formation.is_some() || u.hp == 0
        {
            self.economy.commuting.remove(&id);
            return false;
        }
        // advance_movement publishes tick + 1 at the end of this phase.
        // Consume an appointment due then during this step.
        let landing = self.tick.0 + 1;
        // A trip under way sleeps until its turn: an earlier wake ends it, but
        // for the first one after its order or after a load.
        let restored = self.order_diagnostics.restored_at;
        let just_loaded = restored.is_some_and(|at| at + 1 >= self.tick.0);
        if landing < due
            && (actor.planning_since + 1 >= self.tick.0 || just_loaded)
            && !self.commute_is_visible(u.position, to)
            && !self.combat.chased.contains(id)
        {
            self.agenda.schedule(Phase::Mover, id, due - 1);
            return true;
        }
        let quiet =
            landing >= due && self.quiet_commute(index, to) && !self.combat.chased.contains(id);
        let arrival = if !quiet {
            None
        } else if self.position_occupied(index, to, false) {
            self.other_gather_contact(index, to)
        } else {
            Some(to)
        };
        if arrival.is_none() {
            // A due, unseen detour has already paid for the whole walk.
            // If its endpoint was taken, walk only the last few steps.
            if quiet
                && !self.interaction_line_clear(u.kind, u.position, to)
                && let Some(at) = self.free_beside(index, to)
            {
                self.place_commuter(index, at);
            } else {
                self.interrupt_commute(index);
            }
        }
        self.stop_movement(index);
        changed.push(id);
        let Some(at) = arrival else {
            self.route_metrics.commute_fallbacks += 1;
            if self.spent_gather_approach(id) {
                // stop_movement woke the job. Gathering follows movement.
                return true;
            }
            // We are inside the mover pass. Its active set will be rebuilt
            // from survivors. Keep a new walk in that pass so it steps or
            // gets a wake, even when nobody will issue it another order.
            match self.issue_task_move(id, to) {
                Ok(true) => return false,
                Ok(false) => {}
                Err(error) => self.set_movement_error(index, Some(error)),
            }
            self.rest_without_job(index);
            return true;
        };
        if at != to {
            self.economy.gatherers.set_work_position(id, at);
        }
        self.place_commuter(index, at);
        // Its site may have been finished by others on the way.
        self.rest_without_job(index);
        self.route_metrics.commute_arrivals += 1;
        true
    }

    /// A trip that ends early leaves the walker as far as it would have come,
    /// not where it set out: a crew sent on from tile to tile of a road would
    /// lose every way it had begun. Only a clear straight way has such a
    /// point; behind an obstacle the walker still starts again.
    pub(crate) fn interrupt_commute(&mut self, index: usize) -> Option<BookedTrip> {
        let id = self.units[index].state.id;
        let (due, to) = self.economy.commuting.remove(&id)?;
        let actor = &self.units[index];
        let (unit, start) = (actor.state, actor.planning_since);
        let trip = Some(BookedTrip {
            due,
            to,
            unit,
            order: actor.order,
        });
        let elapsed = self.tick.0.min(due).saturating_sub(start);
        let Some(mut order) = actor.order.filter(|o| o.destination == to) else {
            return trip;
        };
        if elapsed == 0
            || unit.hp == 0
            || actor.formation.is_some()
            || self.embarked(id)
            || !self.interaction_line_clear(unit.kind, unit.position, to)
        {
            return trip;
        }
        let way = order;
        let mut done = (u64::from(way.segment_length) * elapsed / (due - start)) as u32;
        // Others may stand there now: back along the way to a free spot.
        let at = loop {
            let at = interpolate(way, done);
            if done == 0 || !self.position_occupied(index, at, false) {
                break at;
            }
            done = done.saturating_sub(512);
        };
        if done == 0 {
            return trip;
        }
        order.origin = at;
        order.segment_length = way.segment_length - done;
        order.travelled = 0;
        self.units[index].order = Some(order);
        self.place_commuter(index, at);
        trip
    }

    /// The nearest free ground round `to`, on its side of every wall.
    fn free_beside(&self, index: usize, to: WorldPosition) -> Option<WorldPosition> {
        let unit = &self.units[index].state;
        (1..=4)
            .flat_map(|ring| {
                [
                    (0, -1),
                    (-1, 0),
                    (1, 0),
                    (0, 1),
                    (-1, -1),
                    (1, -1),
                    (-1, 1),
                    (1, 1),
                ]
                .map(|(x, y)| WorldPosition::new(to.x + x * ring * 512, to.y + y * ring * 512))
            })
            .find(|&at| {
                self.config.valid_ground_position(at)
                    && self.body_position_clear(unit.kind, at)
                    && !self.watched_tile(at.tile_floor())
                    && !self.destination_point_reserved(at, unit.id)
                    && !self.position_occupied(index, at, false)
                    && self.interaction_line_clear(unit.kind, at, to)
            })
    }

    /// The order that ended the trip was refused: the walker is where it was
    /// and arrives as booked.
    pub(super) fn resume_commute(&mut self, index: usize, trip: Option<BookedTrip>) {
        let Some(trip) = trip else {
            return;
        };
        self.units[index].order = trip.order;
        if self.units[index].state.position != trip.unit.position {
            self.place_commuter(index, trip.unit.position);
        }
        self.units[index].state = trip.unit;
        let id = trip.unit.id;
        self.economy.commuting.insert(id, (trip.due, trip.to));
    }

    fn place_commuter(&mut self, index: usize, to: WorldPosition) {
        let actor = &mut self.units[index];
        let from = actor.state.position;
        actor.state.previous_position = from;
        actor.state.position = to;
        let after = actor.state;
        self.track_unit_step(after.id, from.tile_floor(), &after);
        let bucket = ChunkCoord::from_position(to);
        if self.units[index].bucket != bucket {
            self.move_bucket(index, bucket);
        }
        self.update_unit_vision(after.id);
        self.index_destination(after.id);
    }
}
