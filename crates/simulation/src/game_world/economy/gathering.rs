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
mod jobs;
mod positions;
mod steps;
pub(crate) use jobs::{Gatherers, WorkTarget};
pub(crate) use positions::WorkPositions;
mod remote;
mod replacement;
pub(crate) use remote::RemoteTrip;
mod returning;
mod sleep;
pub(crate) use sleep::GatherSleep;
mod dozing;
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
        let full = !self.animal_has_work_slot(a.id, a.kind, id);
        let unreachable = !full && !self.walking_resource_reachable(id, a.position.tile_floor());
        if full || unreachable || !self.resource_has_work_spot(id, a.position.tile_floor()) {
            // A full carcass frees a slot in time; one this hunter cannot
            // walk to never will, so the hunt ends instead of being retried.
            let none = if unreachable {
                GameWorldError::Unreachable.into()
            } else {
                EconomyError::InvalidResource
            };
            a = self
                .next_food_animal(player, a.position.tile_floor(), a.kind, a.id, id)
                .ok_or(none)?;
            if a.hp > 0 || a.task != crate::AnimalTask::Carcass {
                self.issue_hunt(player, &[id], a.id)?;
                return Ok(());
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
        let unit = self
            .unit(id)
            .filter(|u| u.hp > 0 && !self.embarked(u.id))
            .ok_or(EconomyError::UnknownEntity)?;
        if unit.player != player {
            return Err(EconomyError::NotOwner);
        }
        if !matches!(unit.kind, UnitKind::Villager | UnitKind::FishingShip) {
            return Err(EconomyError::WrongUnitKind);
        }
        if !self.economy.gatherers.contains_key(&id)
            && self.economy.gatherers.len() >= self.economy.limits.gatherers
        {
            return Err(EconomyError::Capacity);
        }
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return Err(EconomyError::InvalidResource);
        };
        let node = overlay
            .resource_by_id_with_cancel(generator, node_id, &|| false)
            .map_err(GameWorldError::Environment)?
            .filter(|node| overlay.resource_available(*node))
            .ok_or(EconomyError::InvalidResource)?;
        if (unit.kind == UnitKind::FishingShip
            && !matches!(
                node.object,
                aoe_map::ObjectKind::ShoreFish | aoe_map::ObjectKind::DeepFish
            ))
            || (unit.kind == UnitKind::Villager && node.object == aoe_map::ObjectKind::DeepFish)
        {
            return Err(EconomyError::InvalidResource);
        }
        if self.economy.stewards.automatic
            && (!self.managed_target_allowed(id, position(node.tile)?)
                || !self.walking_resource_reachable(id, node.tile))
        {
            return Err(EconomyError::InvalidResource);
        }
        // A refused order leaves the unit's current job alone.
        self.begin_gather(id, node.id, node.tile, node.kind, None)?;
        self.economy.builders.remove(&id);
        Ok(())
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
                || self.remote_gather(id, sink)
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

    fn gather_step(
        &mut self,
        id: EntityId,
        task: &mut GatherTask,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
    ) -> bool {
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
            if task.fish.is_some()
                && self.units[index].state.kind == UnitKind::FishingShip
                && self.units[index].last_movement_error == Some(GameWorldError::Unreachable)
            {
                return self.retry_fishing_approach(id, task);
            }
            if task.farm.is_some()
                || (task.fish.is_some() && self.units[index].state.kind.is_naval())
                || task.approach_failures >= MAX_APPROACH_FAILURES
            {
                return false;
            }
            if self.units[index].last_movement_error != Some(GameWorldError::Unreachable)
                && task.traffic_retries.checked_add(1).is_some()
            {
                // A route that ran out of wait or budget is traffic, not a
                // proven refusal: the job asks again after a cooldown. Contact
                // resets the count, so a spot that never clears still ends.
                if self.tick.0 < task.retry_tick {
                    return true;
                }
                task.traffic_retries += 1;
                // Each unchanged retry waits twice as long (3 s up to 24 s).
                task.retry_tick = self.tick.0
                    + ((u64::from(self.config.tick_hz) * 3)
                        << task.traffic_retries.saturating_sub(1).min(3));
                self.set_movement_error(index, None);
                let tried = self.approach_resource(id, task.tile);
                if task.animal.is_none() && tried.is_ok() {
                    task.work_position = self.movement_order(id).map(|o| o.destination);
                    self.units[index].state.task = UnitTask::Moving;
                    return true;
                }
            }
            task.approach_failures += 1;
            if task.animal.is_some() {
                return self.replacement_animal(id, task);
            }
            if task.fish.is_some() {
                return self.replacement_fish(id, task);
            }
            let failed = task.tile;
            if self.replacement_failed_resource(id, task) {
                self.steward_note_failed_gather(id, failed, task.kind);
                return true;
            }
            // A certified worksite with nearby traffic can still clear.
            // A disconnected patch never gets the same order again.
            if self.gather_traffic_blocked(id)
                && self.walking_resource_reachable(id, failed)
                && self.queue_resource_approach(id, failed)
            {
                return true;
            }
            self.steward_note_failed_gather(id, failed, task.kind);
            return false;
        }
        if task.phase == GatherPhase::Returning {
            let unit = self.units[index].state;
            if !self.at_dropoff(unit, task) {
                if let Some(tile) = task.return_target.take() {
                    task.failed_dropoffs.insert(tile);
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
        if (task.farm.is_none() && !self.at_work_position(id, task.tile))
            || (task.farm.is_some()
                && (tile.x.abs_diff(task.tile.x) > 1 || tile.y.abs_diff(task.tile.y) > 1))
        {
            // A finished/cancelled approach is never proof of work contact.
            return self.resume_resource(id, task);
        }
        if task.phase == GatherPhase::Approaching {
            task.approach_failures = 0;
            task.traffic_retries = 0;
            task.repick_misses = 0;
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
        self.units[index].state.task = if task.fish.is_some() {
            UnitTask::Fishing
        } else if task.farm.is_some() {
            UnitTask::Farming
        } else if let Some(animal) = task.animal {
            self.carcass_task(animal)
        } else {
            UnitTask::Gathering
        };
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
        task.credits += rate;
        // Millionths retain stacked 1.15 * 1.15 = 1.3225 exactly.
        let threshold = u64::from(self.config.tick_hz) * 1_000_000;
        if task.credits < threshold {
            return true;
        }
        task.credits -= threshold;
        if task.farm.is_some() || task.animal.is_some() {
            let left = if let Some(animal) = task.animal {
                self.deplete_carcass(animal)
            } else {
                task.farm.and_then(|farm| self.deplete_farm(farm))
            };
            let Some(left) = left else {
                if task.farm.is_some() {
                    // Work can be ready before FARM has produced its next
                    // food. Keep one ready cycle, not an unbounded work bank.
                    task.credits = threshold;
                    self.count_gather(Count::FarmWaits, 1);
                    return true;
                }
                return false;
            };
            let amount = self.units[index]
                .state
                .carried
                .map_or(0, |load| load.amount)
                + 1;
            self.units[index].state.carried = Some(CarriedResource {
                kind: task.kind,
                amount,
            });
            if amount >= self.gather_task_capacity(&self.units[index].state, task) || left == 0 {
                return self.begin_return(id, task);
            }
            return true;
        }
        let depletion = match self.prepare_resource_depletion(task.node, 1) {
            Ok(mutation) if sink(&mutation) => mutation.commit(),
            _ => {
                // Failed storage earns no delayed burst of resources. Retry
                // after a bounded game-time pause, without accruing credits.
                task.credits = 0;
                task.retry_tick = self.tick.0.saturating_add(u64::from(self.config.tick_hz));
                return true;
            }
        };
        if depletion.removed > 0 {
            let amount = self.units[index]
                .state
                .carried
                .map_or(0, |load| load.amount)
                + depletion.removed;
            self.units[index].state.carried = Some(CarriedResource {
                kind: task.kind,
                amount,
            });
            self.economy.depletions.push(depletion);
            if amount >= self.gather_task_capacity(&self.units[index].state, task)
                || depletion.remaining == 0
            {
                return self.begin_return(id, task);
            }
        }
        true
    }
}
