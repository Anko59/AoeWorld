//! A new Steward of a person goes into its Town Center by itself. While the
//! Town Center is full it waits beside it: an ordinary shelter order that holds
//! the Steward's seat and no place, so sheltering villagers come first. Any
//! other order ends it, like every shelter order.
use super::*;

impl GameWorld {
    /// Whether a unit of `kind`, just trained in `building`, stays there.
    pub(in crate::game_world) fn steward_stays_home(
        &self,
        player: PlayerId,
        kind: UnitKind,
        building: EntityId,
    ) -> bool {
        kind == UnitKind::Steward
            && !self.diplomacy.conquests.ai_seats.contains(&player)
            && self
                .building(building)
                .is_some_and(|b| b.kind == BuildingKind::TownCenter)
    }

    pub(in crate::game_world) fn send_steward_home(
        &mut self,
        player: PlayerId,
        steward: EntityId,
        town_center: EntityId,
    ) -> Result<(), EconomyError> {
        match self.issue_garrison(player, steward, town_center) {
            Err(EconomyError::GarrisonFull) => {}
            other => return other,
        }
        self.halt_held(steward);
        let Some(&index) = self.lookup.get(&steward) else {
            return Err(EconomyError::UnknownEntity);
        };
        self.stop_movement(index);
        self.stop_gathering(steward);
        self.units[index].state.task = UnitTask::Idle;
        self.economy.garrison_orders.insert(steward, town_center);
        self.economy.garrison_stewards.insert(town_center, steward);
        self.economy.steward_waiting.insert(steward);
        Ok(())
    }

    /// Takes a place once there is one. True when the Steward stands at the
    /// door and can enter now; otherwise it walks there first.
    pub(super) fn admit_waiting_steward(&mut self, steward: EntityId, town: EntityId) -> bool {
        let Some(shelter) = self.building(town) else {
            return false;
        };
        let reserved = self.economy.garrison_reservations.get(&town).copied();
        if shelter.garrison.len() + usize::from(reserved.unwrap_or(0))
            >= usize::from(self.building_garrison_capacity(&shelter))
        {
            return false;
        }
        let footprint = shelter.footprint;
        self.economy.steward_waiting.remove(&steward);
        *self.economy.garrison_reservations.entry(town).or_default() += 1;
        let Some(unit) = self.unit(steward) else {
            return false;
        };
        let at = unit.position.tile_floor();
        if adjacent(footprint, at) || footprint.contains(at) {
            return true;
        }
        // No way there: the order is dropped next tick, like any other.
        if self.approach_garrison(steward, footprint).is_ok() {
            self.units[self.lookup[&steward]].state.task = UnitTask::Moving;
        }
        false
    }
}
