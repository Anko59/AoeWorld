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

    /// The building the owner chose for the load of `task`, while it takes it.
    pub(super) fn chosen_dropoff(&self, player: PlayerId, task: &GatherTask) -> Option<EntityId> {
        task.ordered_dropoff
            .filter(|&to| self.takes_load(player, to, task.kind))
    }

    /// Sends one worker to `building`: with a load it takes, to unload there and be free, else to
    /// stand beside it and keep what it carries. The order replaces its job, a Steward's too.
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
        let (owner, kind) = self
            .economy
            .buildings
            .get(&building)
            .map(|b| (b.player, b.kind))
            .ok_or(EconomyError::UnknownEntity)?;
        if unit.player != player || owner != player {
            return Err(EconomyError::NotOwner);
        }
        let goes = match unit.kind {
            UnitKind::FishingShip => kind == super::super::BuildingKind::Dock,
            // An Engineer carries nothing and walks there with the others.
            worker => worker.builds(),
        };
        if !goes {
            return Err(EconomyError::WrongUnitKind);
        }
        // Before the places are chosen: a Steward's worker may go no farther than its domain.
        self.player_override(id);
        if unit
            .carried
            .is_some_and(|load| self.takes_load(player, building, load.kind))
        {
            // The walk home replaces whatever the worker did.
            self.cancel_transport_journey(id);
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
            match position(tile).and_then(|to| self.issue_contact_order(id, to)) {
                Ok(_) => return Ok(()),
                Err(error) => failure = error,
            }
        }
        Err(failure.into())
    }
}
