//! Farms: a completed farm holds food that one villager works by standing on it.
use super::{BuildingKind, EconomyError, UnitKind};
use crate::GameWorld;
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use aoe_map::ResourceKind;

// Licensed DE DAT: VMFAR/VFFAR work at .53, FARM produces at .40 food/s. From
// the Castle Age this game's farms grow slower, so late stores do not pile up.
pub(super) const FARMER_WORK_HUNDREDTHS: u16 = 53;
/// Food grown in a hundred seconds, by the owner's age from Dark to Imperial.
pub(super) const FARM_PRODUCTION_HUNDREDTHS: [u16; 4] = [40, 40, 34, 28];
pub(super) const FARM_STORAGE_CAPACITY: u16 = 15;

mod production;
pub(crate) use production::{FarmProduction, FarmProgress};

impl GameWorld {
    /// Prepay one reseed at an owned completed Mill, or cancel and refund one.
    pub fn issue_farm_reseed(
        &mut self,
        player: PlayerId,
        mill: EntityId,
        add: bool,
    ) -> Result<(), EconomyError> {
        let wood = self.building_cost(player, BuildingKind::Farm).wood;
        self.mark_building_changed(mill);
        let building = self
            .economy
            .buildings
            .get_mut(&mill)
            .ok_or(EconomyError::UnknownEntity)?;
        if building.player != player {
            return Err(EconomyError::NotOwner);
        }
        if building.kind != BuildingKind::Mill {
            return Err(EconomyError::FarmUnavailable);
        }
        if !building.is_complete() {
            return Err(EconomyError::UnderConstruction);
        }
        let count = building.farm_reseeds;
        if add {
            if count >= 99 {
                return Err(EconomyError::Capacity);
            }
            let state = self
                .economy
                .players
                .get_mut(&player)
                .ok_or(EconomyError::NotOwner)?;
            let stock = &mut state.stockpile;
            if stock.wood < wood {
                return Err(EconomyError::InsufficientResources);
            }
            if self.economy.managed {
                state.check_reserve(
                    crate::Stockpile {
                        wood,
                        ..Default::default()
                    },
                    self.tick.0,
                    u64::from(self.config.tick_hz),
                )?;
            }
            state.debit_stock().wood -= wood;
        } else {
            if count == 0 {
                return Err(EconomyError::FarmUnavailable);
            }
            let state = self
                .economy
                .players
                .get_mut(&player)
                .ok_or(EconomyError::NotOwner)?;
            let stock = &mut state.stockpile;
            stock.wood = stock.wood.saturating_add(wood);
        }
        building.farm_reseeds = if add { count + 1 } else { count - 1 };
        self.remember_changed_buildings();
        Ok(())
    }

    /// The last load has been delivered. Rebuild in place with normal work
    /// time, then construction's usual completion path restores this farmer.
    pub(super) fn reseed_farm(&mut self, worker: EntityId, farm: EntityId) -> bool {
        let Some(old) = self.building(farm).map(|b| b.into_owned()) else {
            return false;
        };
        // Fish Traps collapse when spent; they are rebuilt, not reseeded.
        if old.kind != BuildingKind::Farm {
            return false;
        }
        let center = TileCoord::new(
            old.footprint.min.x + old.footprint.width() / 2,
            old.footprint.min.y + old.footprint.height() / 2,
        );
        let mill = self
            .player_buildings_of(old.player, BuildingKind::Mill)
            .filter(|b| b.is_complete() && b.farm_reseeds > 0)
            .min_by_key(|b| (super::dropoff::ring_distance(b.footprint, center), b.id))
            .map(|b| b.id);
        let Some(mill) = mill else {
            return false;
        };
        let Some(queue) = self.building_mut(mill) else {
            return false;
        };
        if queue.farm_reseeds == 0 {
            return false;
        }
        queue.farm_reseeds -= 1;
        let food = self.farm_food(old.player);
        let Some(building) = self.building_mut(farm) else {
            self.refund_reseed(mill);
            return false;
        };
        building.state = super::ConstructionState::UnderConstruction;
        building.work_done = 0;
        building.hp = 1;
        building.food_remaining = Some(food);
        self.land_building_changed(farm);
        // The owner paid for this sowing: an enemy near it does not take the field.
        if !self.assign_builders(&[worker], |_| farm) {
            self.economy.buildings.insert(farm, old);
            self.mark_building_changed(farm);
            self.refund_reseed(mill);
            return false;
        }
        // Unfinished again, so builders must find it, and its completion takes
        // it off the index like any other site.
        self.index_foundation(farm, old.player, old.footprint);
        self.update_building_vision(farm);
        true
    }

    fn refund_reseed(&mut self, mill: EntityId) {
        if let Some(building) = self.building_mut(mill) {
            building.farm_reseeds = building.farm_reseeds.saturating_add(1);
        }
    }

    /// Order a villager to work `farm`. A farm takes one farmer at a time.
    pub fn issue_farm(
        &mut self,
        player: PlayerId,
        id: EntityId,
        farm: EntityId,
    ) -> Result<(), EconomyError> {
        let unit = self
            .unit(id)
            .filter(|u| u.hp > 0 && !self.embarked(u.id))
            .ok_or(EconomyError::UnknownEntity)?;
        if unit.player != player {
            return Err(EconomyError::NotOwner);
        }
        let building = self.building(farm).ok_or(EconomyError::UnknownEntity)?;
        // A Fish Trap is worked by Fishing Ships, a Farm by villagers.
        let (worker, field) = if building.kind == BuildingKind::FishTrap {
            (UnitKind::FishingShip, BuildingKind::FishTrap)
        } else {
            (UnitKind::Villager, BuildingKind::Farm)
        };
        if unit.kind != worker {
            return Err(EconomyError::WrongUnitKind);
        }
        if building.player != player {
            return Err(EconomyError::NotOwner);
        }
        if building.kind != field {
            return Err(EconomyError::FarmUnavailable);
        }
        if !building.is_complete() {
            return Err(EconomyError::UnderConstruction);
        }
        if building.food_remaining.is_none_or(|food| food == 0)
            || self
                .economy
                .gatherers
                .occupied(super::gathering::WorkTarget::Farm(farm), id)
                > 0
        {
            return Err(EconomyError::FarmUnavailable);
        }
        if !self.economy.gatherers.contains_key(&id)
            && self.economy.gatherers.len() >= self.economy.limits.gatherers
        {
            return Err(EconomyError::Capacity);
        }
        let center = TileCoord::new(
            building.footprint.min.x + building.footprint.width() / 2,
            building.footprint.min.y + building.footprint.height() / 2,
        );
        if self.office_wary(player, center) {
            return Err(EconomyError::FarmUnavailable);
        }
        self.begin_gather(id, 0, center, ResourceKind::Food, Some(farm))?;
        self.economy.builders.remove(&id);
        Ok(())
    }

    /// End `id`'s gather job. A farm whose last food is already on the farmer
    /// would otherwise linger empty and unworkable, so it is removed here.
    pub(crate) fn stop_gathering(&mut self, id: EntityId) {
        if let Some(unit) = self.unit(id) {
            self.economy
                .gatherers
                .notify_walkers_at(unit.position.tile_floor());
        }
        self.player_override(id);
        self.cancel_garrison_order(id);
        self.discard_move_queue_for_order(id);
        self.cancel_hunt(id);
        if let Some(task) = self.economy.gatherers.remove(&id)
            && let Some(farm) = task.farm
        {
            self.remove_spent_farm(farm);
        }
    }

    pub(super) fn remove_spent_farm(&mut self, farm: EntityId) {
        if self.farm_remaining(farm) == Some(0) {
            self.remove_building(farm);
        }
    }

    /// The tiles a worker of `farm` may stand on: a farmer anywhere on its field,
    /// a Fishing Ship beside the trap, whose footprint it cannot enter.
    pub(super) fn farm_work_tiles(&self, farm: EntityId, tile: TileCoord) -> TileRect {
        self.building(farm)
            .filter(|building| building.kind == BuildingKind::Farm)
            .map_or_else(
                || TileRect::from_xywh(tile.x - 1, tile.y - 1, 3, 3),
                |field| field.footprint,
            )
    }

    pub(super) fn farm_remaining(&self, farm: EntityId) -> Option<u16> {
        self.building(farm)?.food_remaining
    }
}
