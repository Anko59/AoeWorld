//! Placing foundations, villagers building them and finishing them.
use super::{
    BuildTask, BuildingKind, ConstructionState, EconomyError, MAX_BUILD_GROUP, Stockpile, UnitKind,
    UnitTask,
    placement::{adjacent, distance_squared, perimeter, position},
};
use crate::{GameWorld, game_world::IdMap};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use aoe_map::ResourceKind;

/// Builders give up after this many failed approaches to one foundation.
const MAX_APPROACH_ATTEMPTS: u8 = 6;

mod clearance;
/// Local automatic construction uses the same reach as gathering hand-offs.
const AUTOMATIC_REACH: i32 = super::VILLAGE_RULES.replacement_radius_tiles;

mod continuation;
pub(crate) mod dispatch;
mod foundations;
mod jobs;
mod progress;
mod reachability;
mod repair;
mod sleep;
pub(crate) use foundations::Foundations;
pub(crate) use jobs::Builders;
pub(crate) use sleep::ConstructionTimers;
pub use sleep::ConstructionWork;

#[cfg(test)]
mod tests;

fn affordable(have: Stockpile, need: Stockpile) -> bool {
    have.food >= need.food
        && have.wood >= need.wood
        && have.gold >= need.gold
        && have.stone >= need.stone
}
pub(super) fn scaled(cost: Stockpile, times: u32) -> Stockpile {
    Stockpile {
        food: cost.food.saturating_mul(times),
        wood: cost.wood.saturating_mul(times),
        gold: cost.gold.saturating_mul(times),
        stone: cost.stone.saturating_mul(times),
    }
}
fn add(stock: &mut Stockpile, amount: Stockpile) {
    stock.food = stock.food.saturating_add(amount.food);
    stock.wood = stock.wood.saturating_add(amount.wood);
    stock.gold = stock.gold.saturating_add(amount.gold);
    stock.stone = stock.stone.saturating_add(amount.stone);
}

impl GameWorld {
    pub(super) fn validate_builders(
        &self,
        player: PlayerId,
        builders: &[EntityId],
        trap: bool,
    ) -> Result<Vec<EntityId>, EconomyError> {
        let mut ids = builders.to_vec();
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() || ids.len() > MAX_BUILD_GROUP {
            return Err(EconomyError::OrderTooLarge);
        }
        for id in &ids {
            let unit = self
                .unit(*id)
                .filter(|u| u.hp > 0 && !self.embarked(u.id))
                .ok_or(EconomyError::UnknownEntity)?;
            if unit.player != player {
                return Err(EconomyError::NotOwner);
            }
            // Only Fishing Ships build Fish Traps; villagers and Engineers
            // build the rest.
            let able = if trap {
                unit.kind == UnitKind::FishingShip
            } else {
                unit.kind.builds()
            };
            if !able {
                return Err(EconomyError::WrongUnitKind);
            }
        }
        // Builders already assigned elsewhere, counted from the group alone.
        let reassigned = ids
            .iter()
            .filter(|id| self.economy.builders.contains_key(id))
            .count();
        let others = self.economy.builders.len() - reassigned;
        if others + ids.len() > self.economy.limits.builders {
            return Err(EconomyError::Capacity);
        }
        Ok(ids)
    }

    pub(in crate::game_world) fn check_buildable(
        &self,
        player: PlayerId,
        kind: BuildingKind,
        segments: u32,
    ) -> Result<Stockpile, EconomyError> {
        let rules = kind.rules();
        let profile = self.civilisation_rules(player);
        let imported = profile.and_then(|p| p.imported_building(kind));
        let buildable = if kind.is_imported() {
            imported.is_some()
        } else {
            rules.buildable && profile.is_none_or(|rules| rules.building_available(kind))
        };
        if !buildable {
            return Err(EconomyError::NotBuildable);
        }
        self.require_age(player, imported.map_or(rules.age, |row| row.age))?;
        if imported
            .and_then(|row| row.required)
            .is_some_and(|tech| !self.has_researched(player, tech))
        {
            return Err(EconomyError::TechRequirementMissing);
        }
        if let Some(required) = rules.requires
            && !self
                .player_buildings_of(player, required)
                .any(|building| building.is_complete())
        {
            return Err(EconomyError::RequirementMissing);
        }
        if self.economy.buildings.len()
            + if kind == BuildingKind::Bridge {
                1
            } else {
                segments as usize
            }
            > self.economy.limits.buildings
        {
            return Err(EconomyError::Capacity);
        }
        let cost = scaled(self.building_cost(player, kind), segments);
        let state = self
            .economy
            .players
            .get(&player)
            .ok_or(EconomyError::NotOwner)?;
        if !affordable(state.stockpile, cost) {
            return Err(EconomyError::InsufficientResources);
        }
        Ok(cost)
    }

    pub(super) fn charge(&mut self, player: PlayerId, cost: Stockpile) {
        if let Some(state) = self.economy.players.get_mut(&player) {
            state.stockpile.food -= cost.food;
            state.stockpile.wood -= cost.wood;
            state.stockpile.gold -= cost.gold;
            state.stockpile.stone -= cost.stone;
        }
    }

    /// Order `builders` to build `kind` with its top-left tile at `origin`, paid
    /// when placed; `queued` appends to their work. A gate follows the wall it is
    /// placed on. Walls use [`GameWorld::issue_build_wall`].
    pub fn issue_build(
        &mut self,
        player: PlayerId,
        builders: &[EntityId],
        kind: BuildingKind,
        origin: TileCoord,
        queued: bool,
    ) -> Result<EntityId, EconomyError> {
        if kind == BuildingKind::Bridge {
            return Err(EconomyError::InvalidFootprint);
        }
        if kind.is_gate() {
            let vertical = self.gate_vertical(player, kind, origin);
            return self.issue_build_gate(player, builders, kind, origin, vertical, queued);
        }
        let builders = self.placement_builders(player, builders, kind == BuildingKind::FishTrap)?;
        self.validate_build_queue(&builders, 1, queued)?;
        let cost = self.check_buildable(player, kind, 1)?;
        let [side, depth] = self.building_footprint(player, kind);
        let far = |at: i32, size: i32| at.saturating_add(size);
        let end = TileCoord::new(far(origin.x, side), far(origin.y, depth));
        let footprint = TileRect::new(origin, end);
        self.validate_explored_footprint(player, footprint)?;
        self.validate_building_placement(player, kind, origin)?;
        if kind != BuildingKind::FishTrap {
            if builders.is_empty() {
                self.validate_foundation_reach(player, &builders, footprint)?;
            } else {
                self.validate_builders_reach(player, &builders, footprint)?;
            }
        }
        let id = self.found_building(player, kind, footprint, cost)?;
        self.step_builders_aside(&builders, id);
        if builders.is_empty() || self.foreign_foundation_blocker(id) {
            self.queue_foundations(&[id], None);
        } else if !self.assign_build_orders(&builders, &[id], queued) {
            let _ = self.issue_cancel_construction(player, id);
            return Err(crate::GameWorldError::Unreachable.into());
        }
        self.remember_changed_buildings();
        Ok(id)
    }

    /// Resume a foundation or repair a damaged completed building of `player`.
    pub fn issue_construct(
        &mut self,
        player: PlayerId,
        builders: &[EntityId],
        building: EntityId,
    ) -> Result<(), EconomyError> {
        let trap = self
            .building(building)
            .is_some_and(|b| b.kind == BuildingKind::FishTrap);
        let builders = self.validate_builders(player, builders, trap)?;
        let state = self
            .economy
            .buildings
            .get(&building)
            .ok_or(EconomyError::UnknownEntity)?;
        if state.player != player {
            return Err(EconomyError::NotOwner);
        }
        if state.is_complete() && state.hp == state.max_hp {
            return Err(EconomyError::AlreadyComplete);
        }
        if self.foreign_foundation_blocker(building)
            || self.office_wary(player, state.footprint.min)
        {
            return Err(EconomyError::InvalidFootprint);
        }
        if self.assign_builders(&builders, |_| building) {
            self.keep_farm(&builders, building);
            Ok(())
        } else {
            Err(crate::GameWorldError::Unreachable.into())
        }
    }

    /// Cancel a foundation. The cost is refunded in proportion to the work
    /// still undone, so a cancel before any progress refunds all of it.
    pub fn issue_cancel_construction(
        &mut self,
        player: PlayerId,
        building: EntityId,
    ) -> Result<(), EconomyError> {
        self.wake_construction(building);
        let state = self
            .economy
            .buildings
            .get(&building)
            .ok_or(EconomyError::UnknownEntity)?;
        if state.player != player {
            return Err(EconomyError::NotOwner);
        }
        if state.state == ConstructionState::Complete {
            return Err(EconomyError::AlreadyComplete);
        }
        let (done, total) = (u128::from(state.work_done), u128::from(state.work_total));
        let cost = state.construction_paid;
        let refund = |amount: u32| (u128::from(amount) * (total - done) / total.max(1)) as u32;
        let refund = Stockpile {
            food: refund(cost.food),
            wood: refund(cost.wood),
            gold: refund(cost.gold),
            stone: refund(cost.stone),
        };
        self.remove_building(building);
        if let Some(state) = self.economy.players.get_mut(&player) {
            add(&mut state.stockpile, refund);
            state.clear_funded_shortage();
        }
        // Their foundation is gone; the per-tick pass releases the builders.
        Ok(())
    }

    /// Change jobs only for builders that can approach their target.
    pub(super) fn assign_builders(
        &mut self,
        builders: &[EntityId],
        target: impl Fn(EntityId) -> EntityId,
    ) -> bool {
        let mut any = false;
        for &builder in builders {
            let building = target(builder);
            let Some((kind, footprint)) = self.building(building).map(|b| (b.kind, b.footprint))
            else {
                continue;
            };
            if self.steward_protects_builder_load(builder, kind) {
                continue;
            }
            // Only a builder that found a route changes jobs; a refusal
            // leaves its current gather or build task as it was.
            if self.approach_building(builder, footprint, 0).is_ok() {
                self.cancel_attack(builder);
                any = true;
                self.steward_hold_job(builder);
                self.stop_gathering(builder);
                self.stop_stray_clock(builder);
                self.economy.builders.insert(
                    builder,
                    BuildTask {
                        building,
                        works_repair: false,
                        attempts: 0,
                        queue: Vec::new(),
                    },
                );
                if let Some(&index) = self.lookup.get(&builder) {
                    self.units[index].state.task = UnitTask::Moving;
                }
            }
        }
        any
    }

    fn release_builder(&mut self, id: EntityId) {
        self.economy.builders.remove(&id);
        if let Some(&index) = self.lookup.get(&id) {
            self.units[index].state.task =
                if self.units[index].state.moving || self.units[index].state.planning {
                    UnitTask::Moving
                } else if self.units[index].state.carried.is_some() {
                    UnitTask::Carrying
                } else {
                    UnitTask::Idle
                };
        }
    }

    pub(super) fn advance_construction(&mut self, changed: &mut Vec<EntityId>) {
        self.hands_meet_sites(changed);
        let mut working = self.wake_before_construction(changed);
        if self.economy.builders.is_empty() {
            self.economy.construction.tick = self.tick.0;
            return;
        }
        let ids = self
            .economy
            .builders
            .awake
            .iter()
            .copied()
            .collect::<Vec<_>>();
        self.economy.construction.visits += ids.len() as u64;
        let before = ids
            .iter()
            .filter_map(|id| self.unit(*id))
            .collect::<Vec<_>>();
        let mut touched = Vec::new();
        // Radius bodies can share a tile without overlapping; work spots stay
        // one builder per perimeter tile, so arrivals skip tiles already held.
        let mut held = ids
            .iter()
            .filter_map(|id| self.unit(*id))
            .filter(|u| matches!(u.task, UnitTask::Building | UnitTask::Seeding))
            .map(|u| u.position.tile_floor())
            .collect::<std::collections::BTreeSet<_>>();
        for id in ids {
            let Some((target, attempts)) = self
                .economy
                .builders
                .get(&id)
                .map(|t| (t.building, t.attempts))
            else {
                continue;
            };
            let Some(&index) = self.lookup.get(&id) else {
                self.economy.builders.remove(&id);
                continue;
            };
            if self.unwatched_economy_stops(self.units[index].state.position.tile_floor()) {
                continue;
            }
            let Some(building) = self.building(target) else {
                self.leave_site(id, target);
                continue;
            };
            let seeding = building.kind == BuildingKind::Farm && !building.is_complete();
            let (healthy, footprint) = (
                building.is_complete() && building.hp == building.max_hp,
                building.footprint,
            );
            if healthy {
                if !self.retry_completed_farm(id, target) {
                    self.leave_site(id, target);
                } else {
                    self.sleep_completed_farm(id, target);
                }
                continue;
            }
            if self.builder_leaves_foundation(id, target) {
                continue;
            }
            // The route chooses an approach, not a mandatory work spot. Start
            // on first free contact that no other worker has reserved. Settled
            // builders retain their work spot when traffic or combat enters it.
            let tile = self.units[index].state.position.tile_floor();
            let settled = matches!(
                self.units[index].state.task,
                UnitTask::Building | UnitTask::Seeding
            );
            if adjacent(footprint, tile)
                && ((self.units[index].order.is_none() && settled)
                    || ((settled || (!held.contains(&tile) && !self.economy.builders.holds(tile)))
                        && self.builder_contact_free(index, target)))
            {
                held.insert(tile);
                if self.units[index].order.is_some() || self.units[index].state.planning {
                    self.stop_movement(index);
                }
                self.units[index].state.face_footprint(footprint);
                self.units[index].state.task = if seeding {
                    UnitTask::Seeding
                } else {
                    UnitTask::Building
                };
                *working.entry(target).or_insert(0) +=
                    self.units[index].state.kind.building_hands();
                // Reaching the site is progress: reset the refusal count.
                if attempts != 0
                    && let Some(task) = self.economy.builders.get_mut(&id)
                {
                    task.attempts = 0;
                }
                continue;
            }
            if self.units[index].order.is_some() || self.units[index].state.planning {
                self.shuffle_to_free_contact(id, footprint, &held);
                if !self.economy.no_sleep && !adjacent(footprint, tile) {
                    self.economy.builders.doze_walk(id);
                }
                continue;
            }
            // Losing one route need not seal the whole perimeter. Recheck
            // reachable contacts below before dropping the construction job.
            let approach = (attempts < MAX_APPROACH_ATTEMPTS)
                .then(|| self.approach_building(id, footprint, usize::from(attempts)));
            let walking = match approach {
                None | Some(Err(crate::GameWorldError::Unreachable)) => {
                    self.leave_site(id, target);
                    continue;
                }
                Some(result) => result.is_ok(),
            };
            if let Some(task) = self.economy.builders.get_mut(&id) {
                task.attempts += 1;
            }
            if walking {
                self.units[index].state.task = UnitTask::Moving;
                if !self.economy.no_sleep && !adjacent(footprint, tile) {
                    self.economy.builders.doze_walk(id);
                }
            } else {
                self.units[index].state.task = UnitTask::Idle;
            }
        }
        self.economy.construction.tick = self.tick.0;
        let mut completed = IdMap::new();
        for (building, count) in working {
            if self.building(building).is_some_and(|b| b.is_complete()) {
                self.repair_building(building, count);
                self.sleep_construction(building, count, false);
            } else {
                match self.clear_foundation(building, &mut touched) {
                    Some(clearance::Obstruction::Foreign) => {
                        self.suspend_occupied_foundation(building, &mut touched);
                    }
                    Some(clearance::Obstruction::Clearing) => {
                        self.sleep_construction(building, count, true);
                    }
                    None => {
                        if let Some(state) = self.add_work(building, count) {
                            self.wake_construction(building);
                            completed.insert(building, state);
                        } else {
                            self.sleep_construction(building, count, false);
                        }
                    }
                }
            }
            self.update_building_vision(building);
        }
        if !completed.is_empty() {
            self.finish_builders(&completed, &mut touched);
        }
        touched.extend(
            before
                .into_iter()
                .filter(|u| self.unit(u.id) != Some(*u))
                .map(|u| u.id),
        );
        touched.sort_unstable();
        touched.dedup();
        changed.extend(touched);
    }
}
