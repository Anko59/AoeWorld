use super::*;
use aoe_core::{PlayerId, TileCoord, TileRect};

const TRAP_DOCK_DISTANCE: i32 = 8;

impl GameWorld {
    /// Completed docks in this territory can supply nearby trap workers.
    /// The perimeter tile must be water the boat can sail to.
    fn steward_trap_dock(&self, boat: GameUnit, s: &Snapshot) -> Option<(TileRect, TileCoord)> {
        let from = boat.position.tile_floor();
        let mut docks: Vec<_> = s
            .buildings
            .iter()
            .filter(|b| b.kind == BuildingKind::Dock && b.is_complete())
            .map(|b| (b.id, b.footprint))
            .collect();
        docks.sort_unstable_by_key(|&(id, rect)| {
            (super::super::super::dropoff::ring_distance(rect, from), id)
        });
        docks.into_iter().find_map(|(_, rect)| {
            super::super::super::placement::perimeter(rect)
                .into_iter()
                .find(|&tile| {
                    WorldPosition::from_tile_center(tile).is_ok_and(|at| s.home.owns_water(at))
                        && self
                            .unit_tile_passable(boat.kind, tile, &|| false)
                            .unwrap_or(false)
                        && !self.economy.blocked_tiles.contains(&tile)
                        && !self.naval_route_disconnected(from, tile)
                })
                .map(|water| (rect, water))
        })
    }

    /// Check existing paid trap work before buying a new foundation.
    pub(super) fn steward_trap_job(
        &mut self,
        boat: GameUnit,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> bool {
        let from = boat.position.tile_floor();
        let avoid = self.economy.steward_homes[&s.steward]
            .stalls
            .get(&boat.id)
            .and_then(|stall| stall.avoid_tile);
        let mut traps: Vec<_> = s
            .buildings
            .iter()
            .filter(|b| {
                b.kind == BuildingKind::FishTrap
                    && b.food_remaining.is_some_and(|food| food > 0)
                    && avoid != Some(b.footprint.min)
                    && avoid != Some(trap_contact(b.footprint))
                    && self
                        .economy
                        .gatherers
                        .count_target(super::super::super::gathering::WorkTarget::Farm(b.id))
                        == 0
                    && self.economy.builders.assigned_count(b.id) == 0
            })
            .map(|b| (b.id, b.footprint, b.is_complete()))
            .collect();
        traps.sort_unstable_by_key(|&(id, rect, _)| {
            (super::super::super::dropoff::ring_distance(rect, from), id)
        });
        if traps.is_empty() || self.steward_trap_dock(boat, s).is_none() {
            return false;
        }
        for (trap, rect, complete) in traps {
            if self.naval_route_disconnected(from, trap_contact(rect)) {
                continue;
            }
            let (errand, result) = if complete {
                (Errand::Farm, self.issue_farm(s.player, boat.id, trap))
            } else {
                let sent = self.issue_construct(s.player, &[boat.id], trap);
                (Errand::Construct, sent)
            };
            if budget.order(work, errand, result.is_ok()) {
                return true;
            }
        }
        false
    }

    pub(super) fn steward_build_trap(
        &mut self,
        boat: GameUnit,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> bool {
        let kind = BuildingKind::FishTrap;
        if !s.complete
            || self
                .player_economy(s.player)
                .is_none_or(|p| p.stockpile.wood < self.building_cost(s.player, kind).wood)
        {
            return false;
        }
        let Some((dock, water)) = self.steward_trap_dock(boat, s) else {
            return false;
        };
        let from = boat.position.tile_floor();
        let [side, depth] = self.building_footprint(s.player, kind);
        // Prefer short trips to the Dock, then short sail to the site. The
        // small search around that dock's wet perimeter is within explored water.
        let mut sites: Vec<_> = (water.y - TRAP_DOCK_DISTANCE..=water.y + TRAP_DOCK_DISTANCE)
            .flat_map(|y| {
                (water.x - TRAP_DOCK_DISTANCE..=water.x + TRAP_DOCK_DISTANCE)
                    .map(move |x| TileCoord::new(x, y))
            })
            .collect();
        sites.sort_unstable_by_key(|&tile| {
            (
                super::super::super::dropoff::ring_distance(dock, tile),
                super::super::super::placement::distance_squared(from, tile),
                tile,
            )
        });
        let avoid = self.economy.steward_homes[&s.steward]
            .stalls
            .get(&boat.id)
            .and_then(|stall| stall.avoid_tile);
        for tile in sites {
            let rect = TileRect::from_xywh(tile.x, tile.y, side, depth);
            budget.site(work);
            if avoid == Some(tile)
                || !s.home.covers_shore(rect, 0)
                || self.validate_explored_footprint(s.player, rect).is_err()
                || self
                    .validate_building_placement(s.player, kind, tile)
                    .is_err()
                || self.naval_route_disconnected(water, trap_contact(rect))
            {
                continue;
            }
            let placed = self.issue_build(s.player, &[boat.id], kind, tile, false);
            work.founded(&placed);
            budget.order(work, Errand::Build, placed.is_ok());
            if let Ok(id) = placed {
                if let Some(building) = self.building(id) {
                    s.buildings.push(building.into_owned());
                }
                return true;
            }
        }
        false
    }

    /// Renewal is ordinary rebuilding, charged at the current cost. Player
    /// traps still collapse, and any refused replacement leaves the ship free.
    pub(in crate::game_world::economy) fn steward_rebuild_fish_trap(
        &mut self,
        player: PlayerId,
        worker: EntityId,
        footprint: TileRect,
    ) {
        let Some(steward) = self.steward_controller(worker) else {
            return;
        };
        if !self.economy.steward_homes[&steward].covers_shore(footprint, 0) {
            return;
        }
        self.with_order_issuer(crate::OrderIssuer::Steward, |world| {
            world.record_order_decisions(1);
            let _ = world.issue_build(
                player,
                &[worker],
                BuildingKind::FishTrap,
                footprint.min,
                false,
            );
        });
    }
}

fn trap_contact(rect: TileRect) -> TileCoord {
    TileCoord::new(
        rect.min.x + rect.width() / 2,
        rect.min.y + rect.height() / 2,
    )
}
