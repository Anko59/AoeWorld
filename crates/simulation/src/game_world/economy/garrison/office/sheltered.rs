//! Whom the offices let out of a shelter once it is calm. The villagers an
//! office sent in, everywhere; and on a person's Steward's ground every
//! villager inside, however it got there (sent by its owner, or found inside a
//! town just conquered), except those a town bell holds.
use super::*;

/// Whether `held` goes out once calm, in a shelter a Steward watches or not.
pub(super) fn let_out(held: &GarrisonedUnit, stewarded: bool) -> bool {
    held.intent.office
        || (stewarded && held.unit.kind == UnitKind::Villager && held.intent.bell.is_none())
}

impl GameWorld {
    /// The shelters to watch this tick, and whether a person's Steward holds
    /// the ground each stands on. Reads the occupied buildings, once.
    pub(super) fn watched_shelters(
        &mut self,
        seats: &[Seat],
    ) -> BTreeMap<(EntityId, PlayerId, TileCoord), bool> {
        let mut watched: BTreeMap<_, _> = seats
            .iter()
            .map(|seat| ((seat.shelter, seat.player, seat.at), false))
            .collect();
        if self.economy.stewards.homes.is_empty() {
            return watched;
        }
        let occupied: Vec<_> = self
            .economy
            .occupied_garrisons
            .iter()
            .filter_map(|id| self.economy.buildings.get(id))
            .filter(|b| {
                self.safety_turn(b.player)
                    && !self.diplomacy.conquests.ai_seats.contains(&b.player)
                    && b.garrison.iter().any(|g| let_out(g, true))
            })
            .map(|b| (b.id, b.player, b.footprint))
            .collect();
        for (shelter, player, footprint) in occupied {
            let waiting = self
                .economy
                .garrison_stewards
                .get(&shelter)
                .is_some_and(|id| self.economy.steward_waiting.contains(id));
            if waiting || !self.stewards_over(player, footprint).is_empty() {
                watched.insert((shelter, player, footprint_center(footprint)), true);
            }
        }
        watched
    }
}
