//! Streets between buildings that nobody placed by hand.
use super::{BuildingKind, EconomyError, GameWorld, perimeter};
use crate::Stockpile;
use aoe_core::{EntityId, PlayerId, TileRect};

impl GameWorld {
    /// Whether `kind` on `footprint` would touch another building that blocks
    /// the way. Stewards and Vassals skip such a site: they never build on
    /// people, so houses set wall to wall end up around whoever stands there.
    pub(in crate::game_world) fn closes_street(
        &self,
        player: PlayerId,
        kind: BuildingKind,
        footprint: TileRect,
    ) -> bool {
        kind.keeps_street()
            && perimeter(footprint).into_iter().any(|tile| {
                self.building_at_for(player, tile)
                    .and_then(|id| self.economy.buildings.get(&id))
                    .is_some_and(|b| b.kind.keeps_street())
            })
    }

    /// Places a checked foundation and charges it.
    pub(in crate::game_world::economy) fn found_building(
        &mut self,
        player: PlayerId,
        kind: BuildingKind,
        footprint: TileRect,
        cost: Stockpile,
    ) -> Result<EntityId, EconomyError> {
        let touching = self.closes_street(player, kind, footprint);
        let id = self.insert_building(player, kind, footprint, false)?;
        self.route_metrics.sites_without_street += u64::from(touching);
        self.charge(player, cost);
        Ok(id)
    }
}
