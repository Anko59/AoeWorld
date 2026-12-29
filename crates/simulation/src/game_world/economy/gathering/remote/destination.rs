//! Cached destination choice shared by new and recurring office trips.
use super::*;
use aoe_core::{TileRect, WorldPosition};
use aoe_map::RegionReachability;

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
    /// Dock its water reaches, a villager only one it can walk to, a Dock only
    /// with fish.
    /// The answer is kept per site (`TripDropoffs`) and read back while its
    /// drop-off stands finished and owned, and a villager has a way to it.
    /// Trips need only the id and footprint. Neither changes when the production and
    /// construction clocks advance.
    pub(super) fn trip_dropoff(
        &mut self,
        unit: &crate::GameUnit,
        task: &GatherTask,
    ) -> Option<(EntityId, TileRect)> {
        let site = (task.tile, task.kind, task.fish.is_some());
        self.trip_dropoff_at(unit, site, task.trip_origin(unit.position))
    }

    /// `trip_dropoff` for a work site: its tile, resource and whether it is
    /// fish, and where the walk from it begins (`GatherTask::trip_origin`).
    pub(super) fn trip_dropoff_at(
        &mut self,
        unit: &crate::GameUnit,
        (tile, kind, fish): (TileCoord, ResourceKind, bool),
        origin: WorldPosition,
    ) -> Option<(EntityId, TileRect)> {
        let key = trip_site(unit, tile, kind, fish);
        let kept = self.economy.trip_dropoffs.get(unit.player, key);
        match kept {
            Some(None) => return None,
            Some(Some(id)) => {
                if let Some(b) = self
                    .economy
                    .buildings
                    .get(&id)
                    .filter(|b| b.player == unit.player && b.is_complete())
                    .filter(|b| self.trip_way_proved(unit, origin, b.footprint))
                {
                    return Some((id, b.footprint));
                }
            }
            None => {}
        }
        if unit.kind != UnitKind::FishingShip {
            let (found, passed) = self.find_land_dropoff(unit, (tile, kind, fish), origin);
            // Kept only when a new search would find the same: the way to a
            // nearer one that was passed over may open at any time. The region
            // layer keeps its refusal, so asking again is cheap.
            if passed {
                self.route_metrics.trip_dropoffs_passed += 1;
            } else if let Some((id, _)) = found {
                self.economy
                    .trip_dropoffs
                    .insert(unit.player, key, Some(id));
            }
            return found;
        }
        let found = self
            .find_trip_dock(unit, tile, kind)
            .map(|b| (b.id, b.footprint));
        self.economy
            .trip_dropoffs
            .insert(unit.player, key, found.map(|(id, _)| id));
        found
    }

    /// The nearest drop-off a villager has a proved way to, else the nearest a
    /// long way round may lead to; and whether a nearer one without a proved
    /// way was passed over.
    fn find_land_dropoff(
        &self,
        unit: &crate::GameUnit,
        (from, kind, fish): (TileCoord, ResourceKind, bool),
        origin: WorldPosition,
    ) -> (Option<(EntityId, TileRect)>, bool) {
        let (mut passed, mut far) = (false, None);
        let start = self.route_origin(unit.kind, origin).tile_floor();
        // Nearest to the work site: a parked gatherer may stand elsewhere.
        for id in self.land_dropoffs(unit.player, from, kind, fish) {
            let Some(b) = self.economy.buildings.get(&id) else {
                continue;
            };
            match self.trip_way(unit, start, b.footprint) {
                RegionReachability::Unreachable => {}
                RegionReachability::Unknown => far = far.or(Some((id, b.footprint))),
                _ => return (Some((id, b.footprint)), passed),
            }
            passed = true;
        }
        (far, passed)
    }

    /// Whether one short search proves a villager's way to a trip's drop-off.
    /// A fishing ship's answer is forgotten when its water changes.
    pub(super) fn trip_way_proved(
        &self,
        unit: &crate::GameUnit,
        origin: WorldPosition,
        dropoff: TileRect,
    ) -> bool {
        unit.kind == UnitKind::FishingShip
            || self
                .trip_way(
                    unit,
                    self.route_origin(unit.kind, origin).tile_floor(),
                    dropoff,
                )
                .is_reachable()
    }

    /// The walk of a villager from its work to a drop-off.
    fn trip_way(
        &self,
        unit: &crate::GameUnit,
        from: TileCoord,
        dropoff: TileRect,
    ) -> RegionReachability {
        let Some(bucket) = aoe_map::LandBucket::for_radius(unit.kind.collision_radius()) else {
            return RegionReachability::Unreachable;
        };
        let ring = TileRect::new(
            TileCoord::new(dropoff.min.x - 1, dropoff.min.y - 1),
            TileCoord::new(dropoff.max.x + 1, dropoff.max.y + 1),
        );
        self.land_border_way(unit.player, bucket, from, ring)
            .unwrap_or_else(|_| {
                // Retry point by point so one failed page cannot hide a door.
                let mut doors: Vec<_> = ring.border_tiles().collect();
                doors.sort_unstable_by_key(|tile| {
                    let (dx, dy) = (tile.x.abs_diff(from.x), tile.y.abs_diff(from.y));
                    (dx.max(dy), dx.min(dy), tile.y, tile.x)
                });
                self.way_to_any(unit, from, doors)
            })
    }

    fn find_trip_dock(
        &self,
        unit: &crate::GameUnit,
        from: TileCoord,
        kind: ResourceKind,
    ) -> Option<&crate::GameBuilding> {
        self.trip_dock_order(unit.player, from, kind)
            .into_iter()
            .filter_map(|id| self.economy.buildings.get(&id))
            .find(|b| {
                crate::game_world::economy::placement::perimeter(b.footprint)
                    .into_iter()
                    .any(|tile| {
                        self.unit_tile_passable(unit.kind, tile, &|| false)
                            .unwrap_or(false)
                            && !self.naval_route_disconnected(from, tile)
                    })
            })
    }
}

#[cfg(test)]
impl GameWorld {
    /// The drop-off the running trip of `id` is bound for.
    pub(crate) fn running_trip_dropoff(&self, id: EntityId) -> Option<EntityId> {
        Some(self.economy.gatherers.get(&id)?.remote?.dropoff)
    }
}
