//! Which shelters an office lets its villagers out of once calm, and who else
//! a person's Steward counts as its own. Only a villager with the office mark
//! goes out: one an office or a raid sent in, one found inside a town at its
//! capture, and whoever sat in the domain when its Steward took office. One
//! sent in by hand after that stays.
use super::*;

impl GameWorld {
    /// The shelters to watch this tick: the offices' seats, and every building
    /// on a person's Steward's ground that holds a marked villager. Reads the
    /// occupied buildings, once.
    pub(super) fn watched_shelters(
        &mut self,
        seats: &[Seat],
    ) -> BTreeSet<(EntityId, PlayerId, TileCoord)> {
        let mut watched: BTreeSet<_> = seats
            .iter()
            .map(|seat| (seat.shelter, seat.player, seat.at))
            .collect();
        if self.economy.stewards.homes.is_empty() {
            return watched;
        }
        let marked: Vec<_> = self
            .economy
            .occupied_garrisons
            .iter()
            .filter_map(|id| self.economy.buildings.get(id))
            .filter(|b| {
                self.safety_turn(b.player)
                    && !self.diplomacy.conquests.ai_seats.contains(&b.player)
                    && b.garrison.iter().any(|g| g.intent.called_out())
            })
            .map(|b| (b.id, b.player, b.footprint))
            .collect();
        for (shelter, player, footprint) in marked {
            let waiting = self
                .economy
                .garrison_stewards
                .get(&shelter)
                .is_some_and(|id| self.economy.steward_waiting.contains(id));
            if waiting || !self.stewards_over(player, footprint).is_empty() {
                watched.insert((shelter, player, footprint_center(footprint)));
            }
        }
        watched
    }

    /// Marks every villager inside `building` as its office's to let out.
    pub(in crate::game_world) fn mark_sheltered(&mut self, building: EntityId) {
        let unmarked = |g: &GarrisonedUnit| g.unit.kind == UnitKind::Villager && !g.intent.office;
        if !self.economy.buildings.get(&building).is_some_and(|b| {
            !self.diplomacy.conquests.ai_seats.contains(&b.player)
                && b.garrison.iter().any(unmarked)
        }) {
            return;
        }
        let Some(b) = self.building_mut(building) else {
            return;
        };
        for held in &mut b.garrison {
            held.intent.office |= held.unit.kind == UnitKind::Villager;
        }
    }

    /// A person's `steward` takes office: whoever sits in its domain is its
    /// villager from now on.
    pub(in crate::game_world::economy) fn steward_takes_office(
        &mut self,
        player: PlayerId,
        steward: EntityId,
    ) {
        let occupied: Vec<_> = self
            .economy
            .occupied_garrisons
            .iter()
            .filter_map(|id| self.economy.buildings.get(id))
            .filter(|b| b.player == player)
            .map(|b| (b.id, b.footprint))
            .collect();
        for (building, footprint) in occupied {
            if self.stewards_over(player, footprint).contains(&steward) {
                self.mark_sheltered(building);
            }
        }
    }
}
