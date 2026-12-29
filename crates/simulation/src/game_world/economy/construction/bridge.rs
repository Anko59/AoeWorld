//! One variable-length raster bridge with walkable land banks.
use crate::{
    BuildingKind, EconomyError, GameBuilding, GameWorld, GameWorldError, Stockpile, Terrain,
};
use aoe_core::{BridgeSpan, EntityId, PlayerId, TileCoord, TileRect};
use aoe_map::WaterKind;

#[cfg(test)]
#[path = "../../tests/economy/navigation/bridges/work.rs"]
pub(crate) mod work;

impl GameBuilding {
    pub fn contains_tile(&self, tile: TileCoord) -> bool {
        self.bridge_span
            .map_or_else(|| self.footprint.contains(tile), |span| span.contains(tile))
    }

    /// Bridges pay per water tile; all other buildings pay once.
    pub(super) fn construction_cost(&self, cost: Stockpile) -> Stockpile {
        let count = if self.kind == BuildingKind::Bridge {
            (self.footprint.width().max(self.footprint.height()) - 2) as u32
        } else {
            1
        };
        Stockpile {
            food: cost.food * count,
            wood: cost.wood * count,
            gold: cost.gold * count,
            stone: cost.stone * count,
        }
    }
}

impl GameWorld {
    /// Validate the complete raster span before reserving cells or charging.
    pub fn issue_build_bridge(
        &mut self,
        player: PlayerId,
        builders: &[EntityId],
        from: TileCoord,
        to: TileCoord,
        queued: bool,
    ) -> Result<EntityId, EconomyError> {
        let builders = self.placement_builders(player, builders, false)?;
        self.validate_build_queue(&builders, 1, queued)?;
        let snapped = aoe_core::snap_bridge_start(
            from,
            to,
            |tile| match &self.terrain {
                Terrain::Map { generator, .. } => {
                    generator.tile_at(tile).map(|t| t.water != WaterKind::None)
                }
                _ => None,
            },
            |span| {
                self.validate_bridge_placement(player, span).is_ok()
                    && span.tiles().iter().all(|tile| {
                        self.validate_explored_footprint(
                            player,
                            TileRect::from_xywh(tile.x, tile.y, 1, 1),
                        )
                        .is_ok()
                    })
            },
        );
        let mut span = snapped
            .or_else(|| BridgeSpan::new(from, to))
            .ok_or(EconomyError::InvalidFootprint)?;
        let rect = span.footprint();
        let cost =
            self.check_buildable(player, BuildingKind::Bridge, span.tiles().len() as u32 - 2)?;
        for tile in span.tiles() {
            self.validate_explored_footprint(player, TileRect::from_xywh(tile.x, tile.y, 1, 1))?;
        }
        if snapped.is_none() {
            self.validate_bridge_placement(player, span)?;
        }
        self.validate_foundation_reach(player, &builders, rect)?;
        span.wooden = builders.iter().any(|&id| {
            self.unit(id)
                .is_some_and(|unit| unit.kind == crate::UnitKind::Engineer)
        });
        let id =
            self.insert_building_shape(player, BuildingKind::Bridge, rect, false, Some(span))?;
        self.charge(player, cost);
        let on_banks: Vec<_> = self
            .query(rect)
            .0
            .into_iter()
            .filter(|u| {
                let tile = u.position.tile_floor();
                u.hp > 0 && !self.embarked(u.id) && (tile == span.from || tile == span.to)
            })
            .map(|u| u.id)
            .collect();
        self.step_builders_aside(&on_banks, id);
        if builders.is_empty() {
            self.queue_foundations(&[id], None);
        } else if !self.assign_build_orders(&builders, &[id], queued) {
            let _ = self.issue_cancel_construction(player, id);
            return Err(GameWorldError::Unreachable.into());
        }
        self.remember_changed_buildings();
        Ok(id)
    }

    /// Whether a bridge could be placed from bank `from` to bank `to` now.
    pub(crate) fn bridge_site_valid(
        &self,
        player: PlayerId,
        from: TileCoord,
        to: TileCoord,
    ) -> bool {
        BridgeSpan::new(from, to)
            .is_some_and(|span| self.validate_bridge_placement(player, span).is_ok())
    }

    pub fn bridge_footprint(from: TileCoord, to: TileCoord) -> Option<TileRect> {
        Some(BridgeSpan::new(from, to)?.footprint())
    }

    fn validate_bridge_placement(
        &self,
        player: PlayerId,
        span: BridgeSpan,
    ) -> Result<(), EconomyError> {
        #[cfg(test)]
        let mut work = work::Validation::new();
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return Err(EconomyError::InvalidFootprint);
        };
        let tiles = span.tiles();
        if !span
            .footprint()
            .valid(self.config.width_tiles, self.config.height_tiles)
            // The footprint index includes foundations, nonblocking roads,
            // open gates and only the raster cells of angled bridges.
            || tiles.iter().copied().any(|tile| {
                #[cfg(test)]
                { work.visits += 1; }
                self.building_at_for(player, tile).is_some()
            })
        {
            return Err(EconomyError::InvalidFootprint);
        }
        // Road searches also encounter dry obstacles. Reject those spans
        // using physical water before querying units or reading ground and
        // resource data.
        for &tile in &tiles {
            let end = tile == span.from || tile == span.to;
            let water = generator
                .water_at_with_cancel(tile, &|| false)
                .map_err(GameWorldError::Environment)?
                .ok_or(EconomyError::InvalidFootprint)?;
            if (water == WaterKind::None) != end {
                return Err(EconomyError::InvalidFootprint);
            }
        }
        // Own and allied units on a bank are moved aside, as off any
        // foundation; others block it, and so does anyone under the deck.
        if self.query(span.footprint()).0.iter().any(|u| {
            let tile = u.position.tile_floor();
            u.hp > 0
                && !self.embarked(u.id)
                && span.contains(tile)
                && !((tile == span.from || tile == span.to)
                    && self.yields_foundation(player, u.player))
        }) || self
            .ground_relics()
            .any(|(_, at)| span.contains(at.tile_floor()))
        {
            return Err(EconomyError::InvalidFootprint);
        }
        for tile in tiles {
            #[cfg(test)]
            {
                work.ground_reads += 1;
            }
            let end = tile == span.from || tile == span.to;
            let ground = generator
                .walk_at_with_cancel(tile, &|| false)
                .map_err(GameWorldError::Environment)?
                .ok_or(EconomyError::InvalidFootprint)?;
            if overlay.blocks_tile(tile)
                || overlay.bridge_connections(tile).is_some()
                || ground.node.is_some_and(|n| overlay.blocks_node(n))
                || end && !ground.passable
            {
                return Err(EconomyError::InvalidFootprint);
            }
        }
        Ok(())
    }

    /// A save puts a completed bridge's deck back.
    pub(crate) fn restore_bridge_deck(&mut self, span: BridgeSpan) -> bool {
        self.complete_bridge(span)
    }

    pub(super) fn complete_bridge(&mut self, span: BridgeSpan) -> bool {
        let Terrain::Map { overlay, .. } = &mut self.terrain else {
            return false;
        };
        if !overlay.complete_bridge(span) {
            return false;
        }
        self.management_ground_changed(span.footprint());
        for tile in span.tiles() {
            self.economy.blocked_tiles.remove(&tile);
        }
        self.collision_opened(span.footprint());
        true
    }

    pub(super) fn remove_bridge_deck(&mut self, span: BridgeSpan) {
        self.management_ground_changed(span.footprint());
        // Only occupants over underlying blocking water drown. Endpoints and
        // naturally wadeable marsh remain safe when the structure collapses.
        let drowned = self
            .query(span.footprint())
            .0
            .into_iter()
            .filter(|u| {
                let tile = u.position.tile_floor();
                u.hp > 0
                    && !u.kind.is_naval()
                    && tile != span.from
                    && tile != span.to
                    && span.contains(tile)
                    && matches!(&self.terrain, Terrain::Map { generator, .. }
                    if generator.tile_at(tile).is_some_and(|t| !t.passable))
            })
            .map(|u| u.id)
            .collect::<Vec<_>>();
        if let Terrain::Map { overlay, .. } = &mut self.terrain {
            overlay.remove_bridge(span);
        }
        for id in drowned {
            if let Some(&index) = self.lookup.get(&id) {
                self.kill_unit(index);
            }
        }
        self.collision_closed(span.footprint());
        self.collision_opened(span.footprint());
    }
}
