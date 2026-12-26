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
            .buildings
            .values()
            .filter(|b| b.garrison.iter().any(|g| g.unit.player == player))
            .map(|b| b.id)
            .collect::<Vec<_>>();
        self.vision.dirty_buildings.extend(sheltering);
        let units = self
            .economy
            .buildings
            .values_mut()
            .flat_map(|b| &mut b.garrison)
            .chain(
                self.economy
                    .ejections
                    .values_mut()
                    .flat_map(|(_, units)| units),
            );
        for g in units.filter(|g| g.unit.player == player) {
            update(&mut g.unit);
        }
    }
}
