//! Original map terrain with a local recording army at a river: over a
//! completed bridge, or with an Engineer who has yet to lay it.
use crate::{BuildingKind, EconomyError, GameWorld, Terrain, UnitKind};
use aoe_core::{BridgeSpan, EntityId, PlayerId, TileCoord, WorldPosition};
use aoe_map::WaterKind;

fn position(tile: TileCoord) -> Result<WorldPosition, EconomyError> {
    WorldPosition::from_tile_center(tile).map_err(|_| EconomyError::InvalidFootprint)
}

impl GameWorld {
    /// Off-tick local showcase setup. It samples the existing map, never
    /// replaces terrain pages, and leaves the march for an ordinary UI order.
    /// At most 16,384 sample origins, two diagonal axes and 24 tiles per half-span.
    pub fn prepare_captain_river_demo(
        &mut self,
        with_engineer: bool,
    ) -> Result<(EntityId, BridgeSpan, WorldPosition), EconomyError> {
        let side = self.config.width_tiles.min(self.config.height_tiles);
        let low = (side / 2 - 256).max(8);
        let high = (side / 2 + 256).min(side - 8);
        let mut origins: Vec<_> = (low..high)
            .step_by(4)
            .flat_map(|y| (low..high).step_by(4).map(move |x| TileCoord::new(x, y)))
            .collect();
        origins.sort_unstable_by_key(|t| {
            ((t.x - side / 2).pow(2) + (t.y - side / 2).pow(2), t.y, t.x)
        });
        let found = origins
            .into_iter()
            .take(16_384)
            .find_map(|at| {
                if self.demo_water(at) != Some(true) {
                    return None;
                }
                for (dx, dy) in [(1, 1), (1, -1)] {
                    let bank = |sign| {
                        (1..=24)
                            .map(|n| TileCoord::new(at.x + sign * dx * n, at.y + sign * dy * n))
                            .find(|&t| self.demo_water(t) == Some(false))
                    };
                    let (Some(from), Some(to)) = (bank(-1), bank(1)) else {
                        continue;
                    };
                    let Some(span) = BridgeSpan::new(from, to) else {
                        continue;
                    };
                    if !span
                        .tiles()
                        .into_iter()
                        .all(|t| self.demo_water(t) == Some(t != from && t != to))
                    {
                        continue;
                    }
                    let captain = TileCoord::new(from.x - dx * 20, from.y - dy * 20);
                    let goal = TileCoord::new(to.x + dx * 24, to.y + dy * 24);
                    let clear = |t| {
                        position(t).is_ok_and(|p| {
                            self.config.valid_ground_position(p)
                                && self.body_position_clear(UnitKind::BatteringRam, p)
                                && !self.economy.blocked_tiles.contains(&t)
                                && self
                                    .unit_tile_passable(UnitKind::BatteringRam, t, &|| false)
                                    .unwrap_or(false)
                        })
                    };
                    if !clear(captain) || !clear(goal) {
                        continue;
                    }
                    if with_engineer {
                        let bucket =
                            aoe_map::LandBucket::for_radius(UnitKind::Captain.collision_radius())?;
                        // Open ground at two sample points need not belong to
                        // the same walkable banks. Both approaches must work.
                        if !self.bridge_site_valid(PlayerId(0), from, to)
                            || self.land_reachable(PlayerId(0), bucket, captain, from) != Ok(true)
                            || self.land_reachable(PlayerId(0), bucket, to, goal) != Ok(true)
                        {
                            continue;
                        }
                    }
                    let mut soldiers: Vec<_> = (0..625)
                        .map(|n| {
                            let along = -26 + n / 25;
                            let across = n % 25 - 12;
                            TileCoord::new(
                                from.x + dx * along - dy * across,
                                from.y + dy * along + dx * across,
                            )
                        })
                        .filter(|&t| clear(t))
                        .collect();
                    let centre = TileCoord::new(from.x - dx * 13, from.y - dy * 13);
                    soldiers.sort_unstable_by_key(|t| {
                        ((t.x - centre.x).pow(2) + (t.y - centre.y).pow(2), t.y, t.x)
                    });
                    let headcount = 100 + usize::from(with_engineer);
                    soldiers.truncate(headcount);
                    if soldiers.len() == headcount && !soldiers.contains(&captain) {
                        return Some((span, captain, goal, soldiers));
                    }
                }
                None
            })
            .ok_or(EconomyError::InvalidFootprint)?;
        let (span, captain, goal, soldiers) = found;
        for id in self.units().map(|u| u.id).collect::<Vec<_>>() {
            if let Some(&index) = self.lookup.get(&id)
                && self.units[index].state.hp > 0
            {
                self.kill_unit(index);
            }
            self.remove_unit(id);
        }
        self.config.tick_hz = 5; // Four-times showcase clock, same movement rules.
        self.set_fog_disabled(true);
        if !with_engineer {
            self.place_finished_bridge(span)?;
        } else if let Some(player) = self.economy.players.get_mut(&PlayerId(0)) {
            player.stockpile.food = 2_000;
            player.stockpile.wood = 2_000;
            player.stockpile.stone = 1_000;
            self.complete_research(PlayerId(0), crate::Tech::FeudalAge, &mut Vec::new());
            self.complete_research(PlayerId(0), crate::Tech::CastleAge, &mut Vec::new());
        }
        for (n, tile) in soldiers.into_iter().enumerate() {
            let kind = match n {
                100 => UnitKind::Engineer,
                0..40 => UnitKind::Militia,
                40..70 => UnitKind::Archer,
                70..90 => UnitKind::Knight,
                _ => UnitKind::BatteringRam,
            };
            self.spawn_kind(PlayerId(0), kind, position(tile)?)?;
        }
        let g = self.spawn_kind(PlayerId(0), UnitKind::Captain, position(captain)?)?;
        if with_engineer {
            // Keep the destination free for a march click instead of an attack.
            return Ok((g, span, position(goal)?));
        }
        // A far-bank picket makes the recording exercise the march-to-fight
        // transition as well as the crossing. Placement never edits map pages.
        let mut pickets: Vec<_> = (-8..=8)
            .flat_map(|y| (-8..=8).map(move |x| TileCoord::new(goal.x + x, goal.y + y)))
            .filter(|&tile| {
                position(tile).is_ok_and(|p| {
                    self.config.valid_ground_position(p)
                        && self.body_position_clear(UnitKind::Militia, p)
                        && !self.economy.blocked_tiles.contains(&tile)
                        && self
                            .unit_tile_passable(UnitKind::Militia, tile, &|| false)
                            .unwrap_or(false)
                })
            })
            .collect();
        pickets.sort_unstable_by_key(|t| ((t.x - goal.x).pow(2) + (t.y - goal.y).pow(2), t.y, t.x));
        if pickets.len() < 12 {
            return Err(EconomyError::InvalidFootprint);
        }
        for tile in pickets.into_iter().take(12) {
            let id = self.spawn_kind(PlayerId(1), UnitKind::Militia, position(tile)?)?;
            self.issue_stance(PlayerId(1), &[id], aoe_core::CombatStance::StandGround)?;
        }
        Ok((g, span, position(goal)?))
    }

    /// Stand a finished bridge on map water, for local real-map measurements.
    pub fn place_finished_bridge(&mut self, span: BridgeSpan) -> Result<(), EconomyError> {
        self.place_bridge_for(PlayerId(0), span)
    }

    /// Stand a finished bridge of `player` on map water (scenario setup).
    pub(super) fn place_bridge_for(
        &mut self,
        player: PlayerId,
        span: BridgeSpan,
    ) -> Result<(), EconomyError> {
        let id = self.insert_building_shape(
            player,
            BuildingKind::Bridge,
            span.footprint(),
            true,
            Some(span),
        )?;
        if let Terrain::Map { overlay, .. } = &mut self.terrain
            && overlay.add_bridge(span).is_err()
        {
            // No deck, no bridge: a shell left behind would block its tiles.
            self.remove_building(id);
            return Err(EconomyError::Capacity);
        }
        for tile in span.tiles() {
            self.economy.blocked_tiles.remove(&tile);
        }
        self.management_ground_changed(span.footprint());
        self.collision_opened(span.footprint());
        Ok(())
    }

    pub(super) fn demo_water(&self, tile: TileCoord) -> Option<bool> {
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return None;
        };
        let (sample, node) = generator
            .tile_and_node_with_cancel(tile, &|| false)
            .ok()??;
        if overlay.blocks_tile(tile) || node.is_some_and(|n| overlay.blocks_node(n)) {
            return None;
        }
        if sample.water == WaterKind::River {
            Some(true)
        } else if sample.water == WaterKind::None && sample.passable {
            Some(false)
        } else {
            None
        }
    }
}
