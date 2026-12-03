use super::*;

impl GameWorld {
    /// An empty transport's shore order can commission the closest army at
    /// a reachable pickup. Loaded transports keep their ordinary unload order.
    pub fn issue_navy_ferry_from_transport(
        &mut self,
        player: PlayerId,
        transport: EntityId,
        destination: TileCoord,
    ) -> bool {
        let Ok(bank) = self.validate_transport(player, transport) else {
            return false;
        };
        if !self.transport_cargo(transport).is_empty() || !self.tile_passable(destination) {
            return false;
        }
        let Some(landing) = self.unloading_shore(destination, bank) else {
            return false;
        };
        let Some(harbor) = self.navy_dock_near(player, &[bank], landing) else {
            return false;
        };
        let Some((army, from)) = self.navy_ferry_pickup(player, bank, destination) else {
            return false;
        };
        let Ok(admiral) = self.appoint_navy(player, harbor, &[transport]) else {
            return false;
        };
        self.issue_navy_intent(
            player,
            admiral,
            Intent::ongoing(Goal::Navy(NavyGoal::Ferry { army, from }), destination),
        )
    }

    fn navy_ferry_pickup(
        &self,
        player: PlayerId,
        bank: TileCoord,
        destination: TileCoord,
    ) -> Option<(OfficeId, TileCoord)> {
        let reach = 16;
        let area = aoe_core::TileRect::from_xywh(
            bank.x - reach,
            bank.y - reach,
            2 * reach + 1,
            2 * reach + 1,
        )
        .clamp(self.config.width_tiles, self.config.height_tiles);
        let mut closest = None;
        self.visit_units_in_rect(area, |unit| {
            if unit.kind != UnitKind::General || unit.player != player || unit.hp == 0 {
                return;
            }
            let from = unit.position.tile_floor();
            let distance = distance_squared(bank, from);
            let key = (distance, unit.id);
            if from == destination
                || distance > (reach as u64).pow(2)
                || closest.as_ref().is_some_and(|(prior, _, _)| key >= *prior)
            {
                return;
            }
            if let Some(army) = self.office_held_by(OfficeRank::General, unit.id)
                && self.tile_passable(from)
                && self.boarding_shore(from, bank).is_some()
            {
                closest = Some((key, army.id, from));
            }
        });
        closest.map(|(_, army, from)| (army, from))
    }
}
