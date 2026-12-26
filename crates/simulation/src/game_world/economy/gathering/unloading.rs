//! The owner's click on a drop-off building: loads are brought there.
//! A load its owner ordered to a building goes nowhere else while that building takes it.
use super::*;

impl GameWorld {
    /// Whether `building` is a finished one of `player` that takes `kind`.
    pub(super) fn takes_load(
        &self,
        player: PlayerId,
        building: EntityId,
        kind: ResourceKind,
    ) -> bool {
        self.economy.buildings.get(&building).is_some_and(|b| {
            b.player == player
                && b.hp > 0
                && b.is_complete()
                && self.accepts_delivery(player, b.kind, kind)
        })
    }

    /// Sends one worker to `building`: with a load it takes, to unload there and be free, else to
    /// stand beside it and keep what it carries. The order replaces its job.
    pub fn issue_drop_off(
        &mut self,
        player: PlayerId,
        id: EntityId,
        building: EntityId,
    ) -> Result<(), EconomyError> {
        let unit = self
            .unit(id)
            .filter(|u| u.hp > 0 && !self.embarked(id))
            .ok_or(EconomyError::UnknownEntity)?;
        let owner = self
            .economy
            .buildings
            .get(&building)
            .map(|b| b.player)
            .ok_or(EconomyError::UnknownEntity)?;
        if unit.player != player || owner != player {
            return Err(EconomyError::NotOwner);
        }
        if !matches!(unit.kind, UnitKind::Villager | UnitKind::FishingShip) {
            return Err(EconomyError::WrongUnitKind);
        }
        if unit
            .carried
            .is_some_and(|load| self.takes_load(player, building, load.kind))
        {
            // The walk home replaces whatever the worker did.
            self.stop_gathering(id);
            self.cancel_attack(id);
            self.cancel_hunt(id);
            self.economy.builders.remove(&id);
            let index = self.lookup[&id];
            self.stop_movement(index);
            self.set_movement_error(index, None);
            return self.return_cargo(id, Some(building));
        }
        let from = unit.position.tile_floor();
        let mut failure = GameWorldError::Unreachable;
        for tile in self.dropoff_tiles(id, building, &Default::default(), from) {
            match position(tile).and_then(|to| self.issue_move(id, to)) {
                Ok(_) => return Ok(()),
                Err(error) => failure = error,
            }
        }
        Err(failure.into())
    }
}
