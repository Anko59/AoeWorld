//! Which shelters let their villagers out once calm, with an office or after
//! it has ended, and who else a person's Steward counts as its own. Only a villager with the office mark
//! goes out: one an office or a raid sent in, one found inside a town at its
//! capture, and whoever sat in the domain when its Steward took office. One
//! sent in by hand after that stays.
use super::*;

impl GameWorld {
    /// The seats of `realms`, and every other building of a person that holds
    /// a villager to let out: the office that sent it in may be gone. Reads
    /// the occupied buildings, once.
    pub(super) fn watched_shelters(
        &self,
        realms: &[(PlayerId, Vec<Seat>)],
    ) -> Vec<(PlayerId, Vec<Seat>)> {
        let mut watched: BTreeMap<_, _> = realms.iter().cloned().collect();
        for b in self
            .economy
            .occupied_garrisons
            .iter()
            .filter_map(|id| self.economy.buildings.get(id))
            .filter(|b| {
                self.safety_turn(b.player)
                    && !self.diplomacy.conquests.ai_seats.contains(&b.player)
                    && b.garrison.iter().any(|g| g.intent.called_out())
            })
        {
            watched.entry(b.player).or_insert_with(Vec::new).push(Seat {
                player: b.player,
                at: footprint_center(b.footprint),
                shelter: b.id,
            });
        }
        watched.into_iter().collect()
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
