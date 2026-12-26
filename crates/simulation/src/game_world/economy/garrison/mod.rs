//! Bounded shelter orders and occupants, removed from every map/vision index.
use super::placement::{adjacent, distance_squared, perimeter, position};
use crate::{BuildingKind, EconomyError, GameBuilding, GameUnit, GameWorld, UnitKind, UnitTask};
use aoe_core::{EntityId, PlayerId, TileRect};

pub(crate) mod controls;
mod council;
mod hash;
pub(crate) mod office;
mod release;
mod research;
mod sortie;
pub(crate) mod timers;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GarrisonedUnit {
    pub unit: GameUnit,
    pub(crate) next_hit_tick: u64,
    pub(crate) heal_at: u64,
    /// Telemetry of an active Steward's economy; outside the canonical hash.
    pub steward: Option<crate::StewardStatus>,
    /// Allocate the larger work report only for an active Vassal.
    pub vassal: Option<std::sync::Arc<crate::VassalStatus>>,
    /// Owner-visible card of a seated Governor; outside the canonical hash.
    pub governor: Option<crate::GovernorStatus>,
    pub(crate) intent: controls::ShelterIntent,
}

impl BuildingKind {
    pub const fn garrison_capacity(self) -> u8 {
        match self {
            Self::TownCenter => 15,
            Self::Castle => 20,
            Self::Wonder => 6,
            Self::WatchTower | Self::GuardTower | Self::Keep => 5,
            _ => 0,
        }
    }
    pub const fn admits(self, unit: UnitKind) -> bool {
        // Council seats sit in the Palace (the Wonder) and nowhere else; it holds nothing else.
        if matches!(self, Self::Wonder) || unit.is_councillor() {
            return matches!(self, Self::Wonder) && unit.is_councillor();
        }
        (!matches!(unit, UnitKind::Steward) || matches!(self, Self::TownCenter))
            && (!matches!(unit, UnitKind::Governor)
                || matches!(self, Self::TownCenter | Self::Castle))
            && !unit.is_naval()
            && !unit.is_trader()
            && self.garrison_capacity() > 0
            && (matches!(self, Self::Castle)
                || matches!(
                    unit,
                    UnitKind::Villager
                        | UnitKind::Engineer
                        | UnitKind::Steward
                        | UnitKind::Governor
                        | UnitKind::Militia
                        | UnitKind::ManAtArms
                        | UnitKind::Spearman
                        | UnitKind::Archer
                        | UnitKind::Skirmisher
                        | UnitKind::LongSwordsman
                        | UnitKind::Pikeman
                        | UnitKind::Crossbowman
                        | UnitKind::EliteSkirmisher
                        | UnitKind::TwoHandedSwordsman
                        | UnitKind::Champion
                        | UnitKind::Halberdier
                        | UnitKind::Arbalester
                ))
    }
    pub(crate) fn heal_seconds(self) -> u64 {
        if self == Self::Castle { 5 } else { 10 }
    }
}

impl GameWorld {
    /// Ticks per hit point healed inside `kind`; Herbal Medicine heals six
    /// times as fast (+500%).
    pub(crate) fn garrison_heal_ticks(&self, player: PlayerId, kind: BuildingKind) -> u64 {
        let ticks = kind.heal_seconds() * u64::from(self.config.tick_hz);
        if self.has_researched(player, crate::Tech::HerbalMedicine) {
            (ticks / 6).max(1)
        } else {
            ticks
        }
    }

    pub(crate) fn steward_reserved(&self, b: &GameBuilding, except: Option<EntityId>) -> bool {
        b.queued_units().any(|kind| kind == UnitKind::Steward)
            || b.garrison.iter().any(|g| g.unit.kind == UnitKind::Steward)
            || self
                .economy
                .garrison_stewards
                .get(&b.id)
                .is_some_and(|id| Some(*id) != except)
    }

    pub fn issue_garrison(
        &mut self,
        player: PlayerId,
        unit: EntityId,
        building: EntityId,
    ) -> Result<(), EconomyError> {
        let actor = self
            .unit(unit)
            .filter(|u| u.hp > 0)
            .ok_or(EconomyError::UnknownEntity)?;
        let shelter = self.building(building).ok_or(EconomyError::UnknownEntity)?;
        if actor.player != player || shelter.player != player {
            return Err(EconomyError::NotOwner);
        }
        if !shelter.is_complete() {
            return Err(EconomyError::UnderConstruction);
        }
        if actor.holds_relic && shelter.kind == BuildingKind::Monastery {
            return self.issue_deposit_relic(player, unit, building);
        }
        let admitted = if shelter.kind.is_imported() {
            self.building_garrison_capacity(&shelter) > 0
                && !actor.kind.is_naval()
                && !actor.kind.is_trader()
                && actor.kind != UnitKind::Steward
                && actor.kind != UnitKind::Governor
                && !actor.kind.is_councillor()
        } else {
            shelter.kind.admits(actor.kind)
        };
        if actor.holds_relic || !admitted {
            return Err(EconomyError::WrongUnitKind);
        }
        if actor.kind == UnitKind::Steward && self.steward_reserved(&shelter, Some(unit)) {
            return Err(EconomyError::StewardExists);
        }
        if actor.kind == UnitKind::Governor
            && self
                .economy
                .provinces
                .at(shelter.footprint.min)
                .is_some_and(|province| self.province_claimed(player, province, Some(unit)))
        {
            return Err(EconomyError::GovernorExists);
        }
        let reserved = usize::from(
            self.economy
                .garrison_reservations
                .get(&building)
                .copied()
                .unwrap_or(0),
        ) - usize::from(self.economy.garrison_orders.get(&unit) == Some(&building));
        if shelter.garrison.len() + reserved
            >= usize::from(self.building_garrison_capacity(&shelter))
        {
            return Err(EconomyError::GarrisonFull);
        }
        let manager = actor.kind;
        let mut intent = self
            .economy
            .shelter_intents
            .get(&unit)
            .copied()
            .unwrap_or_else(|| self.shelter_intent(actor.kind, unit));
        intent.bell = None;
        let footprint = shelter.footprint;
        if !adjacent(footprint, actor.position.tile_floor())
            && !footprint.contains(actor.position.tile_floor())
        {
            self.approach_garrison(unit, footprint)?;
        } else {
            self.stop_movement(self.lookup[&unit]);
        }
        self.cancel_auto_scout(unit);
        self.stop_gathering(unit);
        self.cancel_attack(unit);
        if actor.kind == UnitKind::Monk {
            self.cancel_relic_order(unit);
        }
        self.economy.builders.remove(&unit);
        self.units[self.lookup[&unit]].state.task = UnitTask::Moving;
        self.cancel_garrison_order(unit);
        self.economy.garrison_orders.insert(unit, building);
        if intent != controls::ShelterIntent::default() {
            self.economy.shelter_intents.insert(unit, intent);
        }
        if manager == UnitKind::Steward {
            self.economy.garrison_stewards.insert(building, unit);
        } else if manager == UnitKind::Vassal {
            self.economy.garrison_vassals.insert((building, unit));
        }
        *self
            .economy
            .garrison_reservations
            .entry(building)
            .or_default() += 1;
        Ok(())
    }

    pub(crate) fn cancel_garrison_order(&mut self, id: EntityId) {
        let Some(building) = self.economy.garrison_orders.remove(&id) else {
            return;
        };
        self.economy.shelter_intents.remove(&id);
        self.economy.garrison_vassals.remove(&(building, id));
        if let Some(count) = self.economy.garrison_reservations.get_mut(&building) {
            if self.economy.garrison_stewards.get(&building) == Some(&id) {
                self.economy.garrison_stewards.remove(&building);
            }
            *count -= 1;
            if *count == 0 {
                self.economy.garrison_reservations.remove(&building);
            }
        }
    }

    pub(in crate::game_world) fn approach_garrison(
        &mut self,
        id: EntityId,
        footprint: TileRect,
    ) -> Result<(), crate::GameWorldError> {
        let actor = self.unit(id).ok_or(crate::GameWorldError::UnknownEntity)?;
        let mut candidates = Vec::new();
        for tile in perimeter(footprint) {
            if self.unit_tile_passable(actor.kind, tile, &|| false)?
                && !self.economy.blocked_tiles.contains(&tile)
            {
                candidates.push(tile);
            }
        }
        candidates.sort_by_key(|tile| {
            (
                self.work_spot_busy(*tile, id),
                distance_squared(actor.position.tile_floor(), *tile),
                tile.y,
                tile.x,
            )
        });
        let mut error = crate::GameWorldError::Unreachable;
        for tile in candidates.into_iter().take(6) {
            match self.issue_task_move(id, position(tile)?) {
                Ok(_) => return Ok(()),
                Err(failure @ crate::GameWorldError::Environment(_)) => return Err(failure),
                Err(failure) => error = failure,
            }
        }
        Err(error)
    }

    /// The shelter will not take this unit: it stays where it is, free.
    fn drop_garrison_order(&mut self, id: EntityId, changed: &mut Vec<EntityId>) {
        self.cancel_garrison_order(id);
        if self.rest_if_order_gone(id) {
            changed.push(id);
        }
    }

    pub(crate) fn advance_garrisons(&mut self, changed: &mut Vec<EntityId>) {
        let _span = self.part_span("combat_garrisons");
        let orders: Vec<_> = self
            .economy
            .garrison_orders
            .iter()
            .map(|(&unit, &building)| (unit, building))
            .collect();
        for (id, building) in orders {
            let Some(unit) = self.unit(id).filter(|u| u.hp > 0) else {
                self.cancel_garrison_order(id);
                continue;
            };
            let Some(shelter) = self
                .building(building)
                .filter(|b| b.hp > 0 && b.is_complete() && b.player == unit.player)
            else {
                self.drop_garrison_order(id, changed);
                continue;
            };
            if !adjacent(shelter.footprint, unit.position.tile_floor())
                && !shelter.footprint.contains(unit.position.tile_floor())
            {
                if !unit.moving && !unit.planning {
                    self.drop_garrison_order(id, changed);
                }
                continue;
            }
            // A second Governor arriving never displaces the seated one: it stays outside.
            if unit.kind == UnitKind::Governor
                && self
                    .economy
                    .provinces
                    .at(shelter.footprint.min)
                    .and_then(|province| self.province_governor(unit.player, province))
                    .is_some_and(|sitting| sitting != id)
            {
                self.drop_garrison_order(id, changed);
                continue;
            }
            let dropoff = shelter.kind;
            let dropoff_player = shelter.player;
            let heal_at = self.tick.0 + self.garrison_heal_ticks(shelter.player, shelter.kind);
            let index = self.lookup[&id];
            let next_hit_tick = self.units[index].next_hit_tick;
            let intent = self.economy.shelter_intents.remove(&id).unwrap_or_default();
            if self.issue_stop(unit.player, id).is_err() {
                self.cancel_garrison_order(id);
                continue;
            }
            let Some(mut unit) = self.unit(id) else {
                continue;
            };
            if let Some(load) = unit.carried
                && self.accepts_delivery(dropoff_player, dropoff, load.kind)
                && self.record_worker_delivery(unit.player, unit.kind, load, None)
            {
                unit.carried = None;
            }
            let restored = unit;
            // Normalize transient map state; ejection assigns the new position.
            unit.position = aoe_core::WorldPosition::new(0, 0);
            unit.previous_position = unit.position;
            unit.facing = crate::Facing::South;
            unit.task = if unit.carried.is_some() {
                UnitTask::Carrying
            } else {
                UnitTask::Idle
            };
            // Sheltering removes the map record, but retains the same living
            // identity and its owner's opt-out from Vassal recruitment.
            let vassal_manual = self.economy.vassals.manual.contains(&id);
            self.detach_map_unit(id);
            if vassal_manual {
                self.economy.vassals.manual.insert(id);
            }
            self.change_unit_census(unit.player, None, Some(unit.kind), 1);
            let Some(shelter) = self.building_mut(building) else {
                self.insert_map_unit(restored, next_hit_tick);
                changed.push(id);
                continue;
            };
            let at = shelter.garrison.partition_point(|g| g.unit.id < id);
            shelter.garrison.insert(
                at,
                GarrisonedUnit {
                    unit,
                    next_hit_tick,
                    heal_at,
                    steward: None,
                    vassal: None,
                    governor: None,
                    intent,
                },
            );
            if unit.kind == UnitKind::Vassal {
                self.activate_vassal(id, building);
            }
            if unit.kind == UnitKind::Governor {
                self.seat_governor(id, building);
            }
            if unit.kind == UnitKind::Steward {
                self.set_steward_town_center(id, Some(building));
            }
            self.economy.occupied_garrisons.insert(building);
            self.wake_garrison(building);
            self.combat.tower_ready.entry(building).or_insert(0);
        }
        self.advance_garrison_healing();
        // Rare blocked destruction exits retry once per second, retaining units.
        if self.tick.0.is_multiple_of(u64::from(self.config.tick_hz)) {
            let pending = std::mem::take(&mut self.economy.ejections);
            for (id, (footprint, occupants)) in pending {
                self.release_destroyed_garrison(id, footprint, occupants, changed);
            }
        }
    }
    /// A save puts a sheltered unit back inside `building`: the steps of an
    /// arrival, without the walk.
    pub(crate) fn shelter_restored(
        &mut self,
        id: EntityId,
        building: EntityId,
        intent: controls::ShelterIntent,
    ) -> bool {
        let Some(kind) = self.building(building).map(|b| b.kind) else {
            return false;
        };
        let Some(&index) = self.lookup.get(&id) else {
            return false;
        };
        let owner = self.building(building).map_or(PlayerId(0), |b| b.player);
        let heal_at = self.tick.0 + self.garrison_heal_ticks(owner, kind);
        let next_hit_tick = self.units[index].next_hit_tick;
        let mut unit = self.units[index].state;
        unit.position = aoe_core::WorldPosition::new(0, 0);
        unit.previous_position = unit.position;
        unit.facing = crate::Facing::South;
        unit.task = if unit.carried.is_some() {
            UnitTask::Carrying
        } else {
            UnitTask::Idle
        };
        self.detach_map_unit(id);
        self.change_unit_census(unit.player, None, Some(unit.kind), 1);
        let Some(shelter) = self.building_mut(building) else {
            return false;
        };
        let at = shelter.garrison.partition_point(|g| g.unit.id < id);
        shelter.garrison.insert(
            at,
            GarrisonedUnit {
                unit,
                next_hit_tick,
                heal_at,
                steward: None,
                vassal: None,
                governor: None,
                intent,
            },
        );
        if unit.kind == UnitKind::Vassal {
            self.activate_vassal(id, building);
        }
        if unit.kind == UnitKind::Governor {
            self.seat_governor(id, building);
        }
        if unit.kind == UnitKind::Steward {
            self.set_steward_town_center(id, Some(building));
        }
        self.economy.occupied_garrisons.insert(building);
        self.wake_garrison(building);
        self.combat.tower_ready.entry(building).or_insert(0);
        true
    }
}
