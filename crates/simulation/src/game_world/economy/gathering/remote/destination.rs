//! Cached destination choice shared by new and recurring office trips.
use super::*;

pub(super) fn trip_site(
    unit: &crate::GameUnit,
    tile: TileCoord,
    kind: ResourceKind,
    fish: bool,
) -> crate::game_world::economy::TripSite {
    use crate::game_world::economy::TripSite;
    if unit.kind == UnitKind::FishingShip {
        TripSite::Water((tile, kind))
    } else {
        TripSite::Land((tile, kind, fish))
    }
}

impl GameWorld {
    /// A gatherer at work holds no drop-off yet: the nearest one it may turn
    /// back to, by a return's rule (`return_dropoff_allowed`): a ship only a
    /// Dock its water reaches, a villager a Dock only with fish.
    /// The answer is kept per site (`TripDropoffs`) and read back while its
    /// drop-off stands finished and owned.
    pub(super) fn trip_dropoff(
        &mut self,
        unit: &crate::GameUnit,
        task: &GatherTask,
    ) -> Option<crate::GameBuilding> {
        let site = (task.tile, task.kind, task.fish.is_some());
        self.trip_dropoff_at(unit, site)
    }

    /// `trip_dropoff` for a work site: its tile, resource and whether it is fish.
    pub(super) fn trip_dropoff_at(
        &mut self,
        unit: &crate::GameUnit,
        (tile, kind, fish): (TileCoord, ResourceKind, bool),
    ) -> Option<crate::GameBuilding> {
        let key = trip_site(unit, tile, kind, fish);
        let kept = self.economy.trip_dropoffs.get(unit.player, key);
        match kept {
            Some(None) => return None,
            Some(Some(id)) => {
                if let Some(b) = self
                    .building(id)
                    .filter(|b| b.player == unit.player && b.is_complete())
                {
                    return Some(b.into_owned());
                }
            }
            None => {}
        }
        let found = self.find_trip_dropoff(unit, (tile, kind, fish));
        self.economy
            .trip_dropoffs
            .insert(unit.player, key, found.as_ref().map(|b| b.id));
        found
    }

    fn find_trip_dropoff(
        &self,
        unit: &crate::GameUnit,
        (from, kind, fish): (TileCoord, ResourceKind, bool),
    ) -> Option<crate::GameBuilding> {
        // From the work site: a parked gatherer may stand elsewhere.
        if unit.kind != UnitKind::FishingShip {
            let id = self.nearest_land_dropoff(unit.player, from, kind, fish)?;
            return self.building(id).map(|b| b.into_owned());
        }
        self.trip_dock_order(unit.player, from, kind)
            .into_iter()
            .filter_map(|id| self.building(id))
            .find(|b| {
                crate::game_world::economy::placement::perimeter(b.footprint)
                    .into_iter()
                    .any(|tile| {
                        self.unit_tile_passable(unit.kind, tile, &|| false)
                            .unwrap_or(false)
                            && !self.naval_route_disconnected(from, tile)
                    })
            })
            .map(|b| b.into_owned())
    }
}
