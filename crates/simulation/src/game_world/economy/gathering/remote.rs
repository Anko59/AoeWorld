//! Office mode (#1370 B2): a gatherer no person watches does not walk its
//! trips. At work on a map resource, fish or a farm, with a finished
//! drop-off it may use (a fishing ship: a Dock on its water), it banks one
//! load a trip (from a farm, what it has grown, up to a load) and dozes in
//! between: no step, no route. A trip is the work of a full load at its
//! gather rate plus the way from the work site to that drop-off and back at
//! its speed, at the pace this game's walking gatherers take (`WalkPace`). Its walks are not
//! walked either (B2b): sent to work, it stops where it stands and its first
//! load also waits for the way there; carrying a load home, it banks it
//! where it stands. It stays parked at that spot. Watched again (a view at
//! unit zoom wakes it), given an order or out of resource, it takes the
//! ordinary step from where it stands and walks to its work. Like the
//! unwatched tier, nothing changes without a human seat. Not an exact
//! shortcut: the replay oracle of work sleep turns it off
//! (`set_unwatched_trips`), as it does with sleep off.
use super::*;
use aoe_core::FIXED_SUBUNITS_PER_TILE;

/// The walk of an unwatched trip over the straight line, in thousandths,
/// until this game's walkers have been timed (`WalkPace`).
const DETOUR_PERMILLE: u64 = 1_100;
/// Walks shorter than this many tiles are not timed: turning and the last
/// step dominate them.
const PACE_MIN_TILES: u64 = 4;

/// The pace of this game's walking gatherers: their walks to work and home,
/// timed from the order to the arrival, over the straight line at their
/// speed, in thousandths, as a running mean (one sample counts 1/16). It
/// holds the detours, the waits for a route and the crowding of a busy
/// game, so an unwatched trip takes what a watched one takes now. Not saved
/// or hashed: a restored game starts from `DETOUR_PERMILLE`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WalkPace {
    permille: u64,
}

impl WalkPace {
    fn sample(&mut self, permille: u64) {
        let permille = permille.clamp(900, 8_000);
        self.permille = if self.permille == 0 {
            permille
        } else {
            (self.permille * 15 + permille) / 16
        };
    }

    pub(crate) fn permille(self) -> u64 {
        if self.permille == 0 {
            DETOUR_PERMILLE
        } else {
            self.permille
        }
    }
}

/// An unwatched gatherer's trips: when the next load is banked, and what
/// it was started with, which any change ends.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RemoteTrip {
    pub(crate) due: u64,
    period: u64,
    load: u16,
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

    /// Runs the trips of an unwatched gatherer on its visit. False: it takes
    /// the ordinary step.
    pub(super) fn remote_gather(
        &mut self,
        id: EntityId,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
    ) -> bool {
        if self.vision.human_seats.is_empty() || self.economy.no_sleep || self.economy.no_trips {
            return false;
        }
        let (Some(&index), Some(task)) = (self.lookup.get(&id), self.economy.gatherers.get(&id))
        else {
            return false;
        };
        match task.remote {
            Some(trip) if self.trip_holds(index, task, &trip) => {
                self.next_trip(id, trip, sink);
                true
            }
            Some(trip) => {
                // A technology or a nudge changes only the timing: the trip
                // is timed again and keeps the part already walked. A
                // reason to stop (an order, a person looking, no resource
                // or drop-off) ends it.
                let retime = self.trip_may_continue(index, task, &trip);
                self.economy
                    .gatherers
                    .update_progress(&id, |task| task.remote = None);
                // Part of a trip already walked, or the way there to work
                // still ahead of it (`start_trips`), carries over.
                let now = self.tick.0;
                let walked = (now + trip.period).saturating_sub(trip.due);
                let ahead = trip.due.saturating_sub(now + trip.period);
                retime && self.start_trips(id, index, walked, ahead)
            }
            None => self.start_trips(id, index, 0, 0),
        }
    }

    /// Nothing the trips were timed with has changed, and no person looks.
    fn trip_holds(&self, index: usize, task: &GatherTask, trip: &RemoteTrip) -> bool {
        let stored = &self.units[index];
        stored.state == trip.unit
            && self
                .player_economy(stored.state.player)
                .is_some_and(|p| p.researched == trip.researched)
            && self.trip_may_continue(index, task, trip)
    }

    /// No order, no person looking, a finished drop-off and resource left.
    fn trip_may_continue(&self, index: usize, task: &GatherTask, trip: &RemoteTrip) -> bool {
        let stored = &self.units[index];
        stored.order.is_none()
            && !self.watched_tile(stored.state.position.tile_floor())
            && !self.watched_tile(task.tile)
            && self.building(trip.dropoff).is_some_and(|b| b.is_complete())
            && self.task_remaining(task).is_some_and(|left| left > 0)
    }

    /// Banks the load due now, or dozes until it is.
    fn next_trip(
        &mut self,
        id: EntityId,
        mut trip: RemoteTrip,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
    ) {
        if self.tick.0 >= trip.due {
            let Some(task) = self.economy.gatherers.get(&id) else {
                return;
            };
            let (kind, tile) = (task.kind, task.tile);
            let remaining = self.task_remaining(task).unwrap_or_default();
            let amount = self
                .harvest(
                    trip.unit.player,
                    task.gather_source(trip.unit.kind),
                    task.target(),
                    remaining,
                    trip.load,
                    sink,
                )
                .map_or(0, |(cargo, _)| cargo);
            if amount > 0 {
                let load = CarriedResource { kind, amount };
                self.record_worker_delivery(trip.unit.player, trip.unit.kind, load, Some(tile));
            }
            trip.due = trip.due.saturating_add(trip.period);
        }
        self.economy
            .gatherers
            .update_progress(&id, |task| task.remote = Some(trip));
        self.economy.gatherers.doze_until(id, trip.due);
    }

    /// A gatherer at work holds no drop-off yet: the nearest one it may turn
    /// back to, by a return's rule (`return_dropoff_allowed`): a ship only a
    /// Dock its water reaches, a villager a Dock only with fish.
    /// The answer is kept per site (`TripDropoffs`) and read back while its
    /// drop-off stands finished and owned.
    fn trip_dropoff(
        &mut self,
        unit: &crate::GameUnit,
        task: &GatherTask,
    ) -> Option<crate::GameBuilding> {
        let site = (task.tile, task.kind, task.fish.is_some());
        self.trip_dropoff_at(unit, site)
    }

    /// `trip_dropoff` for a work site: its tile, resource and whether it is fish.
    fn trip_dropoff_at(
        &mut self,
        unit: &crate::GameUnit,
        (tile, kind, fish): (TileCoord, ResourceKind, bool),
    ) -> Option<crate::GameBuilding> {
        use crate::game_world::economy::TripSite;
        let key = if unit.kind == UnitKind::FishingShip {
            TripSite::Water((tile, kind))
        } else {
            TripSite::Land((tile, kind, fish))
        };
        let kept = self.economy.trip_dropoffs.get(unit.player, key);
        match kept {
            Some(None) => return None,
            Some(Some(id)) => {
                if let Some(b) = self
                    .building(id)
                    .filter(|b| b.player == unit.player && b.is_complete())
                {
                    return Some(b.into_owned());
                }
            }
            None => {}
        }
        let found = self.find_trip_dropoff(unit, (tile, kind, fish));
        self.economy
            .trip_dropoffs
            .insert(unit.player, key, found.as_ref().map(|b| b.id));
        found
    }

    fn find_trip_dropoff(
        &self,
        unit: &crate::GameUnit,
        (from, kind, fish): (TileCoord, ResourceKind, bool),
    ) -> Option<crate::GameBuilding> {
        // From the work site: a parked gatherer may stand elsewhere.
        let ship = unit.kind == UnitKind::FishingShip;
        self.dropoff_order(unit.player, from, kind)
            .into_iter()
            .filter_map(|id| self.building(id))
            .find(|b| {
                let dock = b.kind == crate::BuildingKind::Dock;
                if ship {
                    dock && crate::game_world::economy::placement::perimeter(b.footprint)
                        .into_iter()
                        .any(|tile| {
                            self.unit_tile_passable(unit.kind, tile, &|| false)
                                .unwrap_or(false)
                                && !self.naval_route_disconnected(from, tile)
                        })
                } else {
                    !dock || fish
                }
            })
            .map(|b| b.into_owned())
    }

    /// The first trip of a villager or fishing ship that works a map
    /// resource, fish or a farm, unwatched, with no order and a finished
    /// drop-off for it; false when it does not qualify.
    /// `walked`: ticks of a trip timed before, kept towards the first one;
    /// `ahead`: ticks of the way to work it had still to walk.
    fn start_trips(&mut self, id: EntityId, index: usize, walked: u64, ahead: u64) -> bool {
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
            || !self.task_remaining(task).is_some_and(|left| left > 0)
        {
            return false;
        }
        let site = (task.tile, task.kind, task.fish.is_some());
        let Some(dropoff) = self.trip_dropoff_at(&unit, site) else {
            return false;
        };
        let Some(task) = self.economy.gatherers.get(&id) else {
            return false;
        };
        let rate = self.gather_tick_rate(index, task);
        let load = self.gather_task_capacity(&unit, task);
        if rate == 0 || load == 0 {
            return false;
        }
        let threshold = u64::from(self.config.tick_hz) * 1_000_000;
        let work = (u64::from(load) * threshold).div_ceil(rate);
        let tiles = super::super::dropoff::ring_distance(dropoff.footprint, task.tile).isqrt();
        let walk = 2 * self.office_walk_ticks(&unit, tiles);
        let mut way_there = ahead;
        if task.phase == GatherPhase::Approaching {
            // To the work spot it holds (`office_approach`), else the site.
            let from = unit.position.tile_floor();
            let to = task.work_position.map_or(task.tile, |at| at.tile_floor());
            let tiles = from.x.abs_diff(to.x).max(from.y.abs_diff(to.y));
            way_there = self.office_walk_ticks(&unit, u64::from(tiles));
            let at_work = self.working_task(task);
            self.economy.gatherers.update_progress(&id, |task| {
                task.phase = GatherPhase::Gathering;
                task.approach_failures = 0;
            });
            self.units[index].state.task = at_work;
        }
        let unit = self.units[index].state;
        let trip = RemoteTrip {
            due: self.tick.0 + way_there + (work + walk).saturating_sub(walked),
            period: work + walk,
            load,
            dropoff: dropoff.id,
            researched: self.player_economy(unit.player).map_or(0, |p| p.researched),
            unit,
        };
        self.economy
            .gatherers
            .update_progress(&id, |task| task.remote = Some(trip));
        self.economy.gatherers.doze_until(id, trip.due);
        true
    }

    /// Ticks to walk `tiles` at `unit`'s speed, at this game's pace.
    pub(crate) fn office_walk_ticks(&self, unit: &crate::GameUnit, tiles: u64) -> u64 {
        self.straight_walk_ticks(unit, tiles * self.economy.walk_pace.permille())
            .div_ceil(1_000)
    }

    /// Ticks to walk `tiles` in a straight line at `unit`'s speed.
    fn straight_walk_ticks(&self, unit: &crate::GameUnit, tiles: u64) -> u64 {
        let (subunits, ticks) = self.movement_speed(unit.kind, unit.player);
        (tiles * FIXED_SUBUNITS_PER_TILE as u64 * ticks).div_ceil(subunits.max(1))
    }

    /// A walk to work or home began: it is timed on arrival.
    pub(super) fn start_walk_timer(&self, id: EntityId, task: &mut GatherTask) {
        task.walk_started = self
            .unit(id)
            .map(|u| (self.tick.0, u.position.tile_floor()));
    }

    /// A walk to work or home arrived: its time joins this game's pace.
    pub(super) fn time_walk(&mut self, index: usize, task: &mut GatherTask) {
        let Some((started, from)) = task.walk_started.take() else {
            return;
        };
        let unit = self.units[index].state;
        let to = unit.position.tile_floor();
        let (dx, dy) = (
            u64::from(from.x.abs_diff(to.x)),
            u64::from(from.y.abs_diff(to.y)),
        );
        let tiles = (dx * dx + dy * dy).isqrt();
        if tiles < PACE_MIN_TILES {
            return;
        }
        let straight = self.straight_walk_ticks(&unit, tiles).max(1);
        let taken = self.tick.0.saturating_sub(started);
        self.economy.walk_pace.sample(taken * 1_000 / straight);
    }

    /// The unit's index when office mode plays its walks: a villager or a
    /// fishing ship with trips on, working no animal, neither it nor its
    /// work site watched, and a human seat in the game.
    fn office_walker(&self, id: EntityId, task: &GatherTask) -> Option<usize> {
        if self.vision.human_seats.is_empty()
            || self.economy.no_sleep
            || self.economy.no_trips
            || task.animal.is_some()
            || task.node == DELIVERY_ONLY
        {
            return None;
        }
        let &index = self.lookup.get(&id)?;
        let unit = &self.units[index].state;
        (matches!(unit.kind, UnitKind::Villager | UnitKind::FishingShip)
            && !self.watched_tile(unit.position.tile_floor())
            && !self.watched_tile(task.tile))
        .then_some(index)
    }

    /// Office mode: a villager sent across the land to another Steward does
    /// not walk when no person watches it or the place it would go; its walk
    /// is timed instead (`steward/manager/transfer.rs`).
    pub(crate) fn office_keeps_walker(&self, id: EntityId, to: TileCoord) -> bool {
        !self.vision.human_seats.is_empty()
            && !self.economy.no_sleep
            && !self.economy.no_trips
            && !self.watched_tile(to)
            && self
                .unit(id)
                .is_some_and(|u| !self.watched_tile(u.position.tile_floor()))
    }

    /// B2b: an approach no person watches is not walked when its trips can
    /// start: the unit stops where it stands, holds a free work spot at the
    /// site as `work_position` (the spot a walking worker would have taken,
    /// so a crowded site parks no more workers than it has room for), and
    /// its next visit starts the trips (`start_trips`). False: it walks as a
    /// watched one does.
    pub(super) fn office_approach(&mut self, id: EntityId, task: &mut GatherTask) -> bool {
        let Some(index) = self.office_walker(id, task) else {
            return false;
        };
        let unit = self.units[index].state;
        let reachable = if unit.kind.is_naval() {
            !self.naval_route_disconnected(unit.position.tile_floor(), task.tile)
        } else {
            self.walking_resource_reachable(id, task.tile)
        };
        if !reachable
            || (task.farm.is_none()
                && task.fish.is_none()
                && !self.node_has_work_slot(task.node, id))
            || !self.task_remaining(task).is_some_and(|left| left > 0)
            || self.gather_tick_rate(index, task) == 0
            || self.gather_task_capacity(&unit, task) == 0
            || self.trip_dropoff(&unit, task).is_none()
        {
            return false;
        }
        let spot = if task.farm.is_some() {
            aoe_core::WorldPosition::from_tile_center(task.tile).ok()
        } else {
            self.office_work_spot(index, task.tile)
        };
        let Some(spot) = spot else {
            return false;
        };
        self.park_for_trips(index);
        task.work_position = Some(spot);
        task.walk_started = None;
        true
    }

    /// A contact spot of the resource at `tile` that no worker holds or
    /// stands on, as a walking worker's approach picks one.
    fn office_work_spot(&self, index: usize, tile: TileCoord) -> Option<aoe_core::WorldPosition> {
        let unit = self.units[index].state;
        self.static_work_positions(unit.kind, tile)
            .inner
            .iter()
            .copied()
            .find(|&at| {
                !self.destination_point_reserved(at, unit.id)
                    && !self.position_occupied(index, at, true)
            })
    }

    /// B2b: a load no person watches is banked where its carrier stands, which
    /// then goes back to work there. None: it walks it home.
    pub(super) fn office_return(&mut self, id: EntityId, task: &mut GatherTask) -> Option<bool> {
        let index = self.office_walker(id, task)?;
        let unit = self.units[index].state;
        let load = unit.carried?;
        self.trip_dropoff(&unit, task)?;
        self.record_worker_delivery(unit.player, unit.kind, load, Some(task.tile))
            .then_some(())?;
        self.units[index].state.carried = None;
        self.park_for_trips(index);
        task.walk_started = None;
        task.failed_dropoffs.clear();
        task.return_target = None;
        if self.task_remaining(task).is_some_and(|left| left > 0) {
            task.phase = GatherPhase::Gathering;
            self.units[index].state.task = self.working_task(task);
            return Some(true);
        }
        Some(self.resume_resource(id, task))
    }

    /// Ends the unit's walk, if any, where it stands.
    fn park_for_trips(&mut self, index: usize) {
        let stored = &self.units[index];
        if stored.order.is_some() || stored.state.moving || stored.state.planning {
            let id = stored.state.id;
            self.stop_movement(index);
            self.active_movers.remove(id);
        }
        self.set_movement_error(index, None);
    }

    /// A view at unit zoom arrived over `area`: the gatherers on trips that
    /// stand or work there are woken, so they end their trips and walk to
    /// work at once. One pass over the jobs, only when a view changes.
    pub(crate) fn wake_trips_in_view(&mut self, area: aoe_core::TileRect) {
        let woken: Vec<EntityId> = self
            .economy
            .gatherers
            .iter()
            .filter(|(id, task)| {
                task.remote.is_some()
                    && (area.contains(task.tile)
                        || self.lookup.get(id).is_some_and(|&i| {
                            area.contains(self.units[i].state.position.tile_floor())
                        }))
            })
            .map(|(&id, _)| id)
            .collect();
        for id in woken {
            self.economy.gatherers.wake(id);
        }
    }
}
