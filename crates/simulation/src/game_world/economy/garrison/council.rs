//! The Palace and its council seats (#1973): each seat is trained at the Palace, sits inside
//! it from the moment it is trained, never walks, and dies with the Palace. At most one seat
//! of each role per player. Nothing else of the hierarchy changes when a seat dies.
use super::{GameWorld, GarrisonedUnit, controls::ShelterIntent};
use crate::{EconomyError, UnitKind};
use aoe_core::{EntityId, PlayerId};

impl GameWorld {
    /// The player already holds a seat of this role: sitting in a Palace or queued in one.
    fn councillor_reserved(&self, player: PlayerId, kind: UnitKind) -> bool {
        self.economy.buildings.values().any(|b| {
            b.player == player
                && (b.queued_units().any(|queued| queued == kind)
                    || b.garrison.iter().any(|g| g.unit.kind == kind))
        })
    }

    /// A seat may be queued while the player holds none of its role.
    pub(in crate::game_world::economy) fn councillor_trainable(
        &self,
        player: PlayerId,
        kind: UnitKind,
    ) -> Result<(), EconomyError> {
        if self.councillor_reserved(player, kind) {
            return Err(EconomyError::CouncillorExists);
        }
        Ok(())
    }

    /// A trained seat takes its chair inside the Palace at once: the steps of an arrival,
    /// without a walk. Returns whether the unit sits inside now.
    pub(in crate::game_world::economy) fn seat_councillor(
        &mut self,
        unit: EntityId,
        palace: EntityId,
    ) -> bool {
        self.shelter_restored(unit, palace, ShelterIntent::default())
    }

    /// The Palace fell: a seat inside it dies on the open ground of its footprint, which
    /// raises `ManagerKilled` for the owner. Everything else keeps its last orders.
    pub(in crate::game_world::economy) fn councillor_dies(&mut self, seat: &GarrisonedUnit) {
        if let Some(&index) = self.lookup.get(&seat.unit.id) {
            self.kill_unit(index);
        }
    }
}
