use crate::GameWorld;
use aoe_core::PlayerId;

impl GameWorld {
    pub(crate) fn refresh_sheltered_units(
        &mut self,
        player: PlayerId,
        mut update: impl FnMut(&mut crate::GameUnit),
    ) {
        let sheltering = self
            .economy
            .occupied_garrisons
            .iter()
            .filter_map(|id| self.economy.buildings.get(id))
            .filter(|b| b.garrison.iter().any(|g| g.unit.player == player))
            .map(|b| b.id)
            .collect::<Vec<_>>();
        // Detach only the shelters with affected occupants. The order is
        // still building id, then garrison slot, then pending ejections.
        for id in sheltering {
            let Some(b) = self.economy.buildings.get_mut(&id) else {
                continue;
            };
            self.vision.dirty_buildings.insert(id);
            for g in b.garrison.iter_mut().filter(|g| g.unit.player == player) {
                update(&mut g.unit);
            }
        }
        let units = self
            .economy
            .ejections
            .values_mut()
            .flat_map(|(_, units)| units);
        for g in units.filter(|g| g.unit.player == player) {
            update(&mut g.unit);
        }
    }
}
