//! Derived per-target reservations. Returning workers retain their job/slot.
//! Mutations go through insert/remove so cancellation cannot leak occupancy.
use super::*;
use crate::game_world::movement_step::CellHasher;
use crate::game_world::{IdList, IdMap, IdTree};
use std::collections::HashMap;
use std::hash::BuildHasherDefault;
use std::ops::Deref;

#[derive(
    Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub(crate) enum WorkTarget {
    Node(u64),
    Farm(EntityId),
    Animal(EntityId),
}

impl GatherTask {
    pub(super) fn target(&self) -> WorkTarget {
        if let Some(animal) = self.animal {
            WorkTarget::Animal(animal)
        } else if let Some(farm) = self.farm {
            WorkTarget::Farm(farm)
        } else {
            WorkTarget::Node(self.node)
        }
    }

    pub(super) fn new(
        node: u64,
        tile: TileCoord,
        kind: ResourceKind,
        farm: Option<EntityId>,
    ) -> Self {
        Self {
            woodlot: false,
            node,
            tile,
            kind,
            farm,
            animal: None,
            carcass_kind: None,
            fish: None,
            work_position: None,
            phase: GatherPhase::Approaching,
            approach_failures: 0,
            approach_backoff: 0,
            repick_backoff: 0,
            crowded: false,
            credits: 0,
            dropoff: None,
            ordered_dropoff: None,
            return_target: None,
            failed_dropoffs: Default::default(),
            retry_tick: 0,
            sleep: None,
            remote: None,
            walk_started: None,
            office_spot: None,
        }
    }
}

/// Sleeping subscribers stay with the reservation, which outlives each sleep.
#[derive(Debug, Default)]
pub(super) struct Reservations {
    count: usize,
    pub(super) asleep: IdList,
}

#[derive(Debug, Default)]
pub(crate) struct Gatherers {
    pub(super) tasks: crate::game_world::changes::Reports<GatherTask>,
    members: HashMap<u64, u64, BuildHasherDefault<CellHasher>>,
    pub(super) targets: HashMap<WorkTarget, Reservations, BuildHasherDefault<CellHasher>>,
    pub(super) dozes: super::dozing::Dozes,
    pub(super) parked: super::remote::ParkedSpots,
}

impl Gatherers {
    pub(crate) fn take_changes(&mut self) -> IdTree {
        self.tasks.take_changes()
    }

    /// Every working unit with its resource node and, for farmers, the farm.
    pub(crate) fn assignments(&self) -> Vec<(EntityId, u64, Option<EntityId>)> {
        self.tasks
            .iter()
            .map(|(id, task)| (*id, task.node, task.farm))
            .collect()
    }

    /// Sparse words bound memory by live jobs, even for ever-increasing ids.
    pub(crate) fn contains_key(&self, id: &EntityId) -> bool {
        self.members
            .get(&(u64::from(id.0) >> 6))
            .is_some_and(|word| word & (1_u64 << (id.0 % 64)) != 0)
    }

    pub(super) fn observe_crowd(&mut self, id: EntityId) {
        let mark = self.tasks.get(&id).is_some_and(|task| {
            !task.crowded
                && task.farm.is_none()
                && task.animal.is_none()
                && task.fish.is_none()
                && self.count_target(task.target()) > 10
        });
        if mark && let Some(task) = self.tasks.get_mut(&id) {
            task.crowded = true;
        }
    }

    pub(crate) fn set_work_position(&mut self, id: EntityId, at: aoe_core::WorldPosition) {
        if let Some(task) = self.tasks.get_mut(&id) {
            task.work_position = Some(at);
        }
    }

    /// Change a task's progress fields; its target and membership stay.
    pub(super) fn update_progress(&mut self, id: &EntityId, change: impl FnOnce(&mut GatherTask)) {
        if let Some(task) = self.tasks.get_mut(id) {
            change(task);
        }
    }

    pub(crate) fn count_target(&self, target: WorkTarget) -> usize {
        self.targets.get(&target).map_or(0, |jobs| jobs.count)
    }

    pub(super) fn reserved_target(&self, id: &EntityId) -> Option<WorkTarget> {
        self.tasks.get(id).map(GatherTask::target)
    }

    pub(crate) fn occupied(&self, target: WorkTarget, except: EntityId) -> usize {
        self.count_target(target) - usize::from(self.reserved_target(&except) == Some(target))
    }

    pub(crate) fn insert(&mut self, id: EntityId, task: GatherTask) -> Option<GatherTask> {
        let target = task.target();
        let spot = task.office_spot;
        let old = self.tasks.insert(id, task);
        self.parked
            .replace(old.as_ref().and_then(|t| t.office_spot), spot);
        self.on_insert(id, old.as_ref());
        let previous = old.as_ref().map(GatherTask::target);
        // Progress and phase writes keep the same reservation and membership.
        if previous == Some(target) {
            return old;
        }
        if let Some(previous) = previous {
            self.release_target(previous);
        } else {
            *self.members.entry(u64::from(id.0) >> 6).or_default() |= 1_u64 << (id.0 % 64);
        }
        self.targets.entry(target).or_default().count += 1;
        if self.count_target(target) > 10 {
            self.wake_uncrowded(target);
        }
        old
    }

    fn release_target(&mut self, target: WorkTarget) {
        if let Some(jobs) = self.targets.get_mut(&target) {
            jobs.count -= 1;
            if jobs.count == 0 {
                self.targets.remove(&target);
            }
        }
    }

    pub(crate) fn remove(&mut self, id: &EntityId) -> Option<GatherTask> {
        let task = self.tasks.remove(id)?;
        self.parked.replace(task.office_spot, None);
        self.on_remove(*id, &task);
        let word = u64::from(id.0) >> 6;
        if let Some(bits) = self.members.get_mut(&word) {
            *bits &= !(1_u64 << (id.0 % 64));
            if *bits == 0 {
                self.members.remove(&word);
            }
        }
        self.release_target(task.target());
        Some(task)
    }
}

impl GameWorld {
    pub(super) fn begin_gather_task(
        &mut self,
        id: EntityId,
        mut task: GatherTask,
    ) -> Result<(), EconomyError> {
        // Repeating a job is not a new approach: keep return trips, partial
        // loads and work credits. A failed trip may still be retried explicitly.
        if self
            .economy
            .gatherers
            .get(&id)
            .is_some_and(|old| old.target() == task.target())
            && self
                .lookup
                .get(&id)
                .is_some_and(|&i| self.units[i].last_movement_error.is_none())
        {
            self.player_override(id);
            return Ok(());
        }
        let farm = task.farm;
        let parked = self.office_approach(id, &mut task);
        if parked {
            // Not walked: its trips start where it stands (`remote.rs`).
        } else if task.farm.is_none() && task.animal.is_none() && task.fish.is_none() {
            if !self.admit_resource_approach(id, &mut task) {
                return Err(if self.walking_resource_refused(id, task.tile) {
                    GameWorldError::Unreachable.into()
                } else {
                    EconomyError::ResourceFull
                });
            }
        } else {
            self.approach_resource(id, task.tile)?;
        }
        if !parked {
            task.work_position = self
                .movement_order(id)
                .map(|o| o.destination)
                .or_else(|| self.unit(id).map(|u| u.position));
            self.start_walk_timer(id, &mut task);
        }
        self.player_override(id);
        self.cancel_garrison_order(id);
        self.cancel_hunt(id);
        self.cancel_attack(id);
        let previous_farm = self.economy.gatherers.get(&id).and_then(|task| task.farm);
        let Some(&index) = self.lookup.get(&id) else {
            return Err(EconomyError::UnknownEntity);
        };
        if self.units[index]
            .state
            .carried
            .is_some_and(|load| load.kind != task.kind)
        {
            self.units[index].state.carried = None;
        }
        self.units[index].state.task = if self.units[index].state.carried.is_some() {
            UnitTask::Carrying
        } else {
            UnitTask::Moving
        };
        let keep = self.units[index].state.carried.is_none_or(|load| {
            load.amount < self.gather_task_capacity(&self.units[index].state, &task)
        }) || self.begin_return(id, &mut task);
        if keep {
            self.stop_stray_clock(id);
            self.economy.gatherers.insert(id, task);
            if parked
                && self.order_diagnostics.restoring_jobs
                && self.start_trips(id, index, 0, 0, false, None)
            {
                self.route_metrics.restored_trips += 1;
            }
        } else {
            self.economy.gatherers.remove(&id);
        }
        self.index_destination(id);
        if let Some(unit) = self.unit(id) {
            self.economy
                .gatherers
                .notify_walkers_at(unit.position.tile_floor());
        }
        if let Some(old) = previous_farm
            && Some(old) != farm
        {
            self.remove_spent_farm(old);
        }
        Ok(())
    }

    /// Discovery and existing jobs already resolved the immutable kind.
    /// Slot checks still apply to this worker and current reservations.
    pub(crate) fn known_work_slot(&self, node: u64, kind: ResourceKind, id: EntityId) -> bool {
        self.unit(id).is_some_and(|unit| {
            self.economy.gatherers.occupied(WorkTarget::Node(node), id)
                < slot_limit(kind, unit.kind)
        })
    }

    pub(crate) fn node_has_work_slot(&self, node: u64, id: EntityId) -> bool {
        let Some(unit) = self.unit(id) else {
            return false;
        };
        // Broad admission uses the number of radius-spaced perimeter samples,
        // or the miner cap on gold. Exact terrain, occupancy and reservation
        // checks belong to approach.
        let slots = self.resource_kind_of(node).map_or_else(
            || slot_capacity(unit.kind),
            |kind| slot_limit(kind, unit.kind),
        );
        self.economy.gatherers.occupied(WorkTarget::Node(node), id) < slots
    }

    pub(crate) fn animal_has_light_load(
        &self,
        animal: EntityId,
        kind: crate::AnimalKind,
        worker: EntityId,
    ) -> bool {
        let spots = match kind.role() {
            aoe_core::AnimalRole::Prey => 4,
            aoe_core::AnimalRole::Herdable | aoe_core::AnimalRole::Quarry => 8,
            aoe_core::AnimalRole::Predator => 0,
        };
        self.economy
            .gatherers
            .occupied(WorkTarget::Animal(animal), worker)
            < spots
    }
}

impl Deref for Gatherers {
    type Target = IdMap<GatherTask>;
    fn deref(&self) -> &Self::Target {
        &self.tasks
    }
}

impl<'a> IntoIterator for &'a Gatherers {
    type Item = (&'a EntityId, &'a GatherTask);
    type IntoIter = crate::game_world::IdIter<'a, GatherTask>;
    fn into_iter(self) -> Self::IntoIter {
        self.tasks.iter()
    }
}

/// Villagers who may gather one gold tile at once. A sixth is sent to a free
/// gold tile nearby, or is refused the order rather than stacking on the mine.
pub(crate) const GOLD_MINERS_PER_TILE: usize = 5;

/// Gatherers one resource tile of `kind` takes at once, for a unit of `unit`.
pub(super) fn slot_limit(kind: ResourceKind, unit: UnitKind) -> usize {
    let slots = slot_capacity(unit);
    if kind == ResourceKind::Gold {
        slots.min(GOLD_MINERS_PER_TILE)
    } else {
        slots
    }
}

pub(super) fn slot_capacity(kind: UnitKind) -> usize {
    let radius = kind.collision_radius();
    let side = 1024 + 2 * (radius + 8);
    (4 * (side / (2 * radius + 16))) as usize
}

/// Why a Steward's gather order was refused, as the counters name it.
#[derive(Clone, Copy)]
enum Refusal {
    /// The node is exhausted or unknown.
    Spent,
    /// Outside the town's land, or not joined to the villager's part of it.
    Outside,
    Unreachable,
    /// An armed enemy is near it.
    Danger,
    /// No free place to work at it, or no way to one.
    Crowded,
}
/// The names of `Refusal`, in its order.
pub(crate) const GATHER_REFUSALS: [&str; 5] =
    ["spent", "outside", "unreachable", "danger", "crowded"];

/// The last refusal of a villager at a node, by a hash of the two. Counted
/// only: never saved, hashed or read by the game. Two pairs that share a slot
/// replace each other, so repeats are counted low and never high.
#[derive(Debug, Default)]
pub(crate) struct RefusedPairs(Vec<u32>);

impl RefusedPairs {
    /// Whether this villager's last refusal in the slot was at this node.
    fn repeats(&mut self, id: EntityId, node: u64) -> bool {
        const SLOTS: usize = 1 << 16;
        if self.0.is_empty() {
            self.0 = vec![0; SLOTS];
        }
        let mixed = (node ^ u64::from(id.0).rotate_left(32)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let tag = (mixed as u32).max(1);
        std::mem::replace(&mut self.0[(mixed >> 48) as usize], tag) == tag
    }
}

impl GameWorld {
    fn refuse_gather(&mut self, id: EntityId, node: u64, why: Refusal) -> EconomyError {
        if self.economy.stewards.ordering.is_some() {
            self.route_metrics.gather_refusals[why as usize] += 1;
            let repeats = self.economy.gather_refusals.repeats(id, node);
            self.route_metrics.gather_repeats += u64::from(repeats);
        }
        match why {
            Refusal::Unreachable => GameWorldError::Unreachable.into(),
            Refusal::Crowded => EconomyError::ResourceFull,
            _ => EconomyError::InvalidResource,
        }
    }

    /// An expedition may leave the home circle. It still needs a reachable
    /// workplace, real stock and a free gatherer slot.
    pub(in super::super) fn gather_order(
        &mut self,
        player: PlayerId,
        id: EntityId,
        node_id: u64,
        expedition: bool,
    ) -> Result<(), EconomyError> {
        let steward = self.economy.stewards.ordering.is_some();
        let timed = |world: &Self, name| steward.then(|| world.steward_span(name)).flatten();
        let checking = timed(self, "steward_gather_check");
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
        // A fish this player's ship could not reach is refused before any
        // search, for every asker (#1378).
        if unit.kind == UnitKind::FishingShip
            && self.fish_out_of_reach(player, node_id, unit.position.tile_floor())
        {
            self.refuse_gather(id, node_id, Refusal::Unreachable);
            return Err(GameWorldError::Unreachable.into());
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
            .filter(|node| overlay.resource_available(*node));
        let Some(node) = node else {
            return Err(self.refuse_gather(id, node_id, Refusal::Spent));
        };
        if (unit.kind == UnitKind::FishingShip
            && !matches!(
                node.object,
                aoe_map::ObjectKind::ShoreFish | aoe_map::ObjectKind::DeepFish
            ))
            || (unit.kind == UnitKind::Villager && node.object == aoe_map::ObjectKind::DeepFish)
        {
            return Err(EconomyError::InvalidResource);
        }
        if self.economy.stewards.automatic {
            let why = if !expedition && !self.managed_target_allowed(id, position(node.tile)?) {
                Some(Refusal::Outside)
            } else if self.walking_resource_refused(id, node.tile) {
                Some(Refusal::Unreachable)
            } else if self.office_danger_at(player, node.tile) {
                Some(Refusal::Danger)
            } else {
                None
            };
            if let Some(why) = why {
                return Err(self.refuse_gather(id, node_id, why));
            }
        }
        drop(checking);
        let _starting = timed(self, "steward_gather_start");
        // A refused order leaves the unit's current job alone.
        if let Err(error) = self.begin_gather(id, node.id, node.tile, node.kind, None) {
            self.refuse_gather(id, node_id, Refusal::Crowded);
            return Err(error);
        }
        self.economy.builders.remove(&id);
        Ok(())
    }
}

impl Gatherers {
    pub(crate) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::hash;
        self.tasks.storage_bytes()
            + hash(&self.members)
            + hash(&self.targets)
            + self
                .targets
                .values()
                .map(|j| j.asleep.storage_bytes())
                .sum::<usize>()
            + self.dozes.storage_bytes()
            + self.parked.storage_bytes()
    }
}
