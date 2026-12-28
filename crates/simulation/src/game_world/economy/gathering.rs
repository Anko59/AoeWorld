use super::{
    CarriedResource, EconomyError, GatherPhase, GatherTask, UnitKind, UnitTask,
    placement::{distance_squared, perimeter, position},
};
use crate::{GameWorld, GameWorldError, PreparedResourceDepletion, Terrain};
use aoe_core::{EntityId, PlayerId, TileCoord};
use aoe_map::ResourceKind;

/// Failed approaches a gather job tolerates before it is given up. Land jobs
/// count one per replacement/queue attempt; fishing jobs one per second-long retry.
const MAX_APPROACH_FAILURES: u8 = 8;

mod approach;
mod chunks;
pub(crate) use chunks::{BLOCK_TILES, ResourceSearchWork};
mod harvest;
pub(crate) use harvest::HarvestProgress;
mod jobs;
mod positions;
mod steps;
#[cfg(test)]
pub(crate) use jobs::GOLD_MINERS_PER_TILE;
pub(crate) use jobs::{GATHER_REFUSALS, Gatherers, RefusedPairs, WorkTarget};
pub(crate) use positions::WorkPositions;
mod remote;
mod replacement;
pub(crate) use remote::{RemoteTrip, WalkPace};
mod returning;
mod sleep;
pub(crate) use sleep::GatherSleep;
mod dozing;
mod unloading;
mod walking;
mod work;
pub use work::GatherWork;
pub(crate) use work::{Count, GatherCounters};

#[cfg(test)]
mod tests;

// Map node IDs are even. This order has a load and a drop-off, but no
// resource to resume once the ordinary delivery is complete.
pub(in crate::game_world) const DELIVERY_ONLY: u64 = 1;

impl GameWorld {
    /// Wildlife food uses exactly the normal return/drop-off state machine.
    pub(crate) fn begin_carcass_gather(
        &mut self,
        id: EntityId,
        animal: EntityId,
    ) -> Result<(), EconomyError> {
        if !self.economy.gatherers.contains_key(&id)
            && self.economy.gatherers.len() >= self.economy.limits.gatherers
        {
            return Err(EconomyError::Capacity);
        }
        let mut a = *self.animal(animal).ok_or(EconomyError::InvalidResource)?;
        if a.hp > 0 || a.task != crate::AnimalTask::Carcass || a.food_remaining == 0 {
            return Err(EconomyError::InvalidResource);
        }
        let player = self.unit(id).ok_or(EconomyError::UnknownEntity)?.player;
        let tile = a.position.tile_floor();
        let unreachable = self.walking_resource_refused(id, tile);
        let available = !unreachable && self.resource_has_work_spot(id, tile);
        let crowded = !self.animal_has_light_load(a.id, a.kind, id);
        // Spread a group over nearby prey when possible. Reservations include
        // workers carrying food home, so their count cannot prove a spot is full.
        if crowded || !available {
            if let Some(next) = self.next_food_animal(player, tile, a.kind, a.id, id) {
                if next.hp > 0 || next.task != crate::AnimalTask::Carcass {
                    self.issue_hunt(player, &[id], next.id)?;
                    return Ok(());
                }
                a = next;
            } else if unreachable {
                return Err(GameWorldError::Unreachable.into());
            } else if !available {
                return Err(EconomyError::InvalidResource);
            }
        }
        let mut task = GatherTask::new(0, a.position.tile_floor(), ResourceKind::Food, None);
        task.animal = Some(a.id);
        task.carcass_kind = Some(a.kind);
        self.begin_gather_task(id, task)?;
        let index = self.lookup[&id];
        if self.units[index].state.task == UnitTask::Moving {
            self.units[index].state.task = self.carcass_walk_task(a.id);
        }
        Ok(())
    }

    fn carcass_task(&self, animal: EntityId) -> UnitTask {
        if self
            .animal(animal)
            .is_some_and(|a| a.kind == crate::AnimalKind::Sheep)
        {
            UnitTask::Shepherding
        } else {
            UnitTask::Hunting
        }
    }

    /// Hunters keep their profession on the way to a carcass; a shepherd only
    /// herds while leading a living sheep, so it walks to the carcass.
    pub(super) fn carcass_walk_task(&self, animal: EntityId) -> UnitTask {
        match self.carcass_task(animal) {
            UnitTask::Shepherding => UnitTask::Moving,
            task => task,
        }
    }

    /// The kind of a map resource node, if it exists.
    pub(crate) fn resource_kind_of(&self, id: u64) -> Option<ResourceKind> {
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return None;
        };
        overlay
            .resource_by_id_with_cancel(generator, id, &|| false)
            .ok()
            .flatten()
            .map(|node| node.kind)
    }

    pub fn resource_remaining(&self, id: u64) -> Option<u16> {
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return None;
        };
        overlay.remaining(generator, id)
    }

    pub fn issue_gather(
        &mut self,
        player: PlayerId,
        id: EntityId,
        node_id: u64,
    ) -> Result<(), EconomyError> {
        self.gather_order(player, id, node_id, false)
    }

    /// Start a gather job on a map node or, with `farm`, on a farm building.
    pub(super) fn begin_gather(
        &mut self,
        id: EntityId,
        node: u64,
        tile: TileCoord,
        kind: ResourceKind,
        farm: Option<EntityId>,
    ) -> Result<(), EconomyError> {
        let mut task = GatherTask::new(node, tile, kind, farm);
        if farm.is_none() {
            task.fish = self.fish_object(node);
        }
        self.begin_gather_task(id, task)
    }

    pub(super) fn advance_gathering(
        &mut self,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
        changed: &mut Vec<EntityId>,
    ) {
        self.opening_together(|world| world.visit_gatherers(sink, changed));
    }

    fn visit_gatherers(
        &mut self,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
        changed: &mut Vec<EntityId>,
    ) {
        self.wake_before_gathering(changed);
        self.economy.gatherers.begin_loop();
        let mut cursor = None;
        loop {
            self.wake_walker_contacts();
            let Some(id) = self.economy.gatherers.next_awake(cursor) else {
                break;
            };
            cursor = Some(id);
            self.economy.gatherers.observe_crowd(id);
            self.refine_gather_approach(id);
            if self.gather_visit_skips(id)
                || self.unwatched_unit_stops(id)
                || self.remote_gather(id, sink, changed)
            {
                continue;
            }
            let Some(mut task) = self.economy.gatherers.remove(&id) else {
                continue;
            };
            let Some(&index) = self.lookup.get(&id) else {
                continue;
            };
            let before = self.units[index].state;
            let work_position = task.work_position;
            let phase = task.phase;
            self.count_gather(Count::Steps, 1);
            let keep = self.gather_step(id, &mut task, sink);
            if keep {
                self.try_sleep_gatherer(id, &mut task);
                let dozes = task.sleep.is_some();
                self.stop_stray_clock(id);
                self.economy.gatherers.insert(id, task);
                if dozes {
                    self.economy.gatherers.doze(id);
                }
            } else if self.hunting_target(id).is_none()
                && !self.economy.builders.contains_key(&id)
                && let Some(&index) = self.lookup.get(&id)
            {
                self.units[index].state.task = if self.units[index].state.carried.is_some() {
                    UnitTask::Carrying
                } else {
                    UnitTask::Idle
                };
            }
            if !keep
                || self
                    .economy
                    .gatherers
                    .get(&id)
                    .is_some_and(|t| t.work_position != work_position || t.phase != phase)
            {
                self.index_destination(id);
            }
            if !keep && let Some(unit) = self.unit(id) {
                self.economy
                    .gatherers
                    .notify_walkers_at(unit.position.tile_floor());
            }
            if let Some(after) = self.unit(id)
                && after != before
            {
                self.economy
                    .gatherers
                    .notify_walkers_at(after.position.tile_floor());
                changed.push(after.id);
            }
        }
        self.economy.gatherers.end_loop();
    }

    fn failed_gather_approach(&mut self, index: usize, task: &mut GatherTask) -> bool {
        let _span = self.part_span("gather_failed");
        let unit = self.units[index].state;
        if task.fish.is_some()
            && unit.kind == UnitKind::FishingShip
            && self.units[index].last_movement_error == Some(GameWorldError::Unreachable)
        {
            return self.retry_fishing_approach(unit.id, task);
        }
        // Those who built a farm with it stand in a farmer's way for a moment.
        if task.farm.is_some()
            && !unit.kind.is_naval()
            && self.gather_traffic_blocked(unit.id)
            && !self.walking_resource_refused(unit.id, task.tile)
        {
            self.wait_for_gather_approach(task);
            return true;
        }
        if task.farm.is_some()
            || (task.fish.is_some() && unit.kind.is_naval())
            || task.approach_failures >= MAX_APPROACH_FAILURES
        {
            return false;
        }
        task.approach_failures += 1;
        if task.animal.is_some() {
            return self.replacement_animal(unit.id, task);
        }
        if task.fish.is_some() {
            return self.replacement_fish(unit.id, task);
        }
        let failed = task.tile;
        if self.replacement_failed_resource(unit.id, task) {
            self.steward_note_failed_gather(unit.id, failed, task.kind);
            return true;
        }
        // A certified worksite with nearby traffic can still clear.
        if self.gather_traffic_blocked(unit.id)
            && !self.walking_resource_refused(unit.id, failed)
            && self.queue_resource_approach(unit.id, failed)
        {
            return true;
        }
        self.steward_note_failed_gather(unit.id, failed, task.kind);
        false
    }

    /// What a gatherer at work shows it is doing.
    fn working_task(&self, task: &GatherTask) -> UnitTask {
        if task.fish.is_some() {
            UnitTask::Fishing
        } else if task.farm.is_some() {
            UnitTask::Farming
        } else if let Some(animal) = task.animal {
            self.carcass_task(animal)
        } else {
            UnitTask::Gathering
        }
    }

    fn gather_step(
        &mut self,
        id: EntityId,
        task: &mut GatherTask,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
    ) -> bool {
        let _span = self.part_span("gather_step");
        let Some(&index) = self.lookup.get(&id) else {
            return false;
        };
        if task.phase == GatherPhase::WaitingDropoff {
            if self.tick.0 < task.retry_tick {
                return true;
            }
            // Retry a retained farmer's bounded perimeter search once per
            // second, so opening a route resumes delivery without a new order.
            if task.farm.is_some() {
                task.failed_dropoffs.clear();
            }
            return self.begin_return(id, task);
        }
        if task.phase == GatherPhase::WaitingApproach {
            return self.retry_gather_approach(index, task);
        }
        if self.gather_contact(index, task) {
            self.clear_planner(index);
            self.set_movement_error(index, None);
            let stored = &mut self.units[index];
            stored.order = None;
            stored.route.clear();
            stored.obstruction = None;
            stored.state.moving = false;
            stored.state.planning = false;
            self.refresh_spacing_order(id);
        }
        if self.units[index].order.is_some()
            && !(task.phase == GatherPhase::Returning
                && self.at_dropoff(self.units[index].state, task))
        {
            return true;
        }
        if task.phase == GatherPhase::Approaching && self.units[index].last_movement_error.is_some()
        {
            if self.units[index].last_movement_error == Some(GameWorldError::PathBudgetExceeded)
                && !self.units[index].state.kind.is_naval()
                && task.fish.is_none()
                && task.animal.is_none()
            {
                self.wait_for_gather_approach(task);
                return true;
            }
            return self.failed_gather_approach(index, task);
        }
        if task.phase == GatherPhase::Returning {
            let unit = self.units[index].state;
            if !self.at_dropoff(unit, task) {
                if let Some(tile) = task.return_target.take() {
                    task.failed_dropoffs.insert(tile);
                }
                // A ship's spots round one Dock are its water: one that failed
                // fails them all, so the next search goes to another Dock and
                // never to the next tile of this one (issue 1378).
                if unit.kind.is_naval()
                    && let Some(dock) = task.dropoff
                {
                    let tiles = self.dropoff_tiles_unranked(id, dock, &task.failed_dropoffs);
                    task.failed_dropoffs.extend(tiles);
                }
                return self.begin_return(id, task);
            }
            // Contact with any side finishes the trip, including a route whose
            // original endpoint was on another side of the building.
            self.clear_planner(index);
            self.units[index].order = None;
            self.units[index].route.clear();
            self.units[index].state.moving = false;
            self.units[index].state.planning = false;
            self.refresh_spacing_order(id);
            self.time_walk(index, task);
            if let Some(load) = unit.carried
                && self.record_worker_delivery(
                    unit.player,
                    unit.kind,
                    load,
                    (task.node != DELIVERY_ONLY).then_some(task.tile),
                )
            {
                self.units[index].state.carried = None;
                task.failed_dropoffs.clear();
            }
            return self.resume_resource(id, task);
        }
        let tile = self.units[index].state.position.tile_floor();
        let at_work = match task.farm {
            Some(farm) => self.farm_work_tiles(farm, task.tile).contains(tile),
            None => self.at_work_position(id, task.tile),
        };
        if !at_work {
            // A finished/cancelled approach is never proof of work contact.
            return self.resume_resource(id, task);
        }
        if task.phase == GatherPhase::Approaching {
            self.time_walk(index, task);
            task.approach_failures = 0;
            task.approach_backoff = 0;
            task.repick_backoff = 0;
            task.retry_tick = 0;
            task.work_position = Some(self.units[index].state.position);
        }
        task.phase = GatherPhase::Gathering;
        if let Some(target) = task
            .animal
            .and_then(|id| self.animal(id))
            .map(|a| a.position)
        {
            self.units[index].state.face_towards(target);
        } else {
            self.units[index].state.face_tile(task.tile);
        }
        self.units[index].state.task = self.working_task(task);
        let Some(remaining) = self.task_remaining(task) else {
            return false;
        };
        if remaining == 0
            || self.units[index].state.carried.is_some_and(|load| {
                load.amount >= self.gather_task_capacity(&self.units[index].state, task)
            })
        {
            if self.units[index].state.carried.is_some() {
                return self.begin_return(id, task);
            }
            return self.resume_resource(id, task);
        }
        if self.tick.0 < task.retry_tick {
            return true;
        }
        let rate = self.gather_tick_rate(index, task);
        // Millionths retain stacked 1.15 * 1.15 = 1.3225 exactly.
        let threshold = u64::from(self.config.tick_hz) * 1_000_000;
        // Work kept from an emptied node shortens the trip that starts on the
        // next visit. In view no trip starts, and it would come as a burst.
        if task.credits > threshold && (self.watched_tile(tile) || self.watched_tile(task.tile)) {
            task.credits %= threshold;
        }
        task.credits += rate;
        if task.credits < threshold {
            return true;
        }
        task.credits -= threshold;
        let unit = self.units[index].state;
        let Some((gained, remaining)) =
            self.harvest_task(unit.player, unit.kind, task, remaining, 1, sink)
        else {
            if task.farm.is_some() {
                task.credits = threshold;
                self.count_gather(Count::FarmWaits, 1);
            } else if task.animal.is_some() {
                return false;
            } else {
                // A failed storage transaction earns no delayed burst.
                task.credits = 0;
                task.retry_tick = self.tick.0.saturating_add(u64::from(self.config.tick_hz));
            }
            return true;
        };
        if gained > 0 {
            if unit.carried.is_none() && task.carcass_kind == Some(crate::AnimalKind::Deer) {
                self.wildlife.deer_loads_started += 1;
            }
            let amount = unit.carried.map_or(0, |load| load.amount) + gained;
            self.units[index].state.carried = Some(CarriedResource {
                kind: task.kind,
                amount,
            });
            if amount >= self.gather_task_capacity(&unit, task) || remaining == 0 {
                return self.begin_return(id, task);
            }
        }
        true
    }
}
