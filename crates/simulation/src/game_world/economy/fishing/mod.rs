//! Trial DAT measurements plus current DE overrides (see docs/fishing.md).
use crate::{BuildingKind, EconomyError, GameWorld, GameWorldError, Terrain, UnitKind};
use aoe_core::{PlayerId, TileCoord, TileRect};
use aoe_map::{EnvironmentPageError, ObjectKind, WaterKind};
pub(super) mod navigation;

/// Ships starting within one such square share what one of them learned:
/// whether a fish is reachable depends on where the ship starts.
const OUT_OF_REACH_AREA_TILES: i32 = 32;

fn reach_area(at: TileCoord) -> (i32, i32) {
    (
        at.x.div_euclid(OUT_OF_REACH_AREA_TILES),
        at.y.div_euclid(OUT_OF_REACH_AREA_TILES),
    )
}

impl GameWorld {
    /// The route search of ship `id` from `from` to `to` ran out of work.
    /// If it was going to a fish and the water regions prove `to` cut off
    /// from `from`, the fish is near by air and unreachable by sea: on the
    /// owner's Asia game six ships tried such fish twice each, at about
    /// 4.75M search nodes a try, 57M of 283M route work in 200 ticks (#1378).
    /// The player's ships starting in the same area stop choosing it. A
    /// search that only ran out of work proves nothing and is not kept
    /// (#1524 rule 3), nor is a route that waited too long in the queue.
    pub(crate) fn note_ship_search_limit(
        &mut self,
        id: aoe_core::EntityId,
        from: TileCoord,
        to: TileCoord,
    ) {
        let (Some(unit), Some(task)) = (self.unit(id), self.economy.gatherers.get(&id)) else {
            return;
        };
        if unit.kind != UnitKind::FishingShip || task.fish.is_none() {
            return;
        }
        let key = (unit.player, task.node, reach_area(from));
        if !self.naval_route_disconnected(from, to) {
            return;
        }
        // Drop what water changes have since disproved (each answered from
        // the water regions' kept proofs), then keep the new one.
        let mut memory = std::mem::take(&mut self.economy.fish_out_of_reach);
        memory.retain(|_, &mut (start, target)| self.naval_route_disconnected(start, target));
        memory.insert(key, (from, to));
        self.economy.fish_out_of_reach = memory;
    }

    /// Whether `player`'s ships starting at `at` remember `fish` as out of
    /// reach. The memory holds while the water regions still prove it: the
    /// proof is kept with the chunks it read (its witness), so it lapses
    /// when water there changes, not after a timeout, and is answered from
    /// memory until then.
    pub(crate) fn fish_out_of_reach(&self, player: PlayerId, fish: u64, at: TileCoord) -> bool {
        self.economy
            .fish_out_of_reach
            .get(&(player, fish, reach_area(at)))
            .is_some_and(|&(_, to)| self.naval_route_disconnected(at, to))
    }
}

impl GameWorld {
    pub(crate) fn nearest_fish(
        &self,
        worker: aoe_core::EntityId,
        origin: TileCoord,
        exclude: u64,
    ) -> Option<aoe_map::ResourceNode> {
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return None;
        };
        let unit = self.unit(worker)?;
        let naval = unit.kind == UnitKind::FishingShip;
        let mut nearest = None;
        let mut score = (u64::MAX, u64::MAX);
        let radius = super::VILLAGE_RULES.replacement_radius_tiles;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let tile = TileCoord::new(origin.x + dx, origin.y + dy);
                let distance = super::placement::distance_squared(origin, tile);
                if distance > (radius as u64).pow(2) {
                    continue;
                }
                if let Some(node) = generator.object_at(tile)
                    && node.id != exclude
                    && aoe_core::WorldPosition::from_tile_center(node.tile)
                        .is_ok_and(|at| self.managed_target_allowed(worker, at))
                    && overlay.resource_available(node)
                    && (node.object == ObjectKind::ShoreFish
                        || (naval && node.object == ObjectKind::DeepFish))
                    && !(naval && self.fish_out_of_reach(unit.player, node.id, origin))
                    && (distance, node.id) < score
                    && self.walking_resource_reachable(worker, node.tile)
                {
                    score = (distance, node.id);
                    nearest = Some(node);
                }
            }
        }
        nearest
    }
    /// Validate a site against public buildings and the player's private plans.
    pub fn validate_building_placement(
        &self,
        player: PlayerId,
        kind: BuildingKind,
        origin: TileCoord,
    ) -> Result<(), EconomyError> {
        let [side, depth] = self.building_footprint(player, kind);
        let footprint = if kind.is_gate() {
            self.gate_footprint(kind, origin, self.gate_vertical(player, kind, origin))
        } else {
            TileRect::new(
                origin,
                TileCoord::new(
                    origin.x.saturating_add(side),
                    origin.y.saturating_add(depth),
                ),
            )
        };
        if kind == BuildingKind::Bridge {
            return Err(EconomyError::InvalidFootprint);
        }
        let shore = crate::civilisation::Catalogue(self.civilisation_rules(player))
            .building(kind)
            .is_some_and(|row| row.shoreline);
        if (shore || kind == BuildingKind::FishTrap)
            && self
                .ground_relics()
                .any(|(_, at)| footprint.contains(at.tile_floor()))
        {
            return Err(EconomyError::InvalidFootprint);
        }
        if kind == BuildingKind::FishTrap {
            return self.validate_fish_trap_placement(player, footprint);
        }
        if !shore {
            self.validate_footprint_ground(player, kind, footprint)?;
            // Gates cross fords like the walls they sit in, either orientation.
            if kind.is_gate() {
                return Ok(());
            }
            return self.validate_dry_footprint(footprint);
        }
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return Err(EconomyError::InvalidFootprint);
        };
        if footprint.min.x < 0
            || footprint.min.y < 0
            || footprint.max.x > self.config.width_tiles
            || footprint.max.y > self.config.height_tiles
            // Indexed: a scan of every unit and building per check grew with
            // the map (3.3G of France's steady ticks, Steward docks).
            || self.any_unit_in_rect(footprint)
            || (footprint.min.y..footprint.max.y).any(|y| {
                (footprint.min.x..footprint.max.x)
                    .any(|x| self.building_at(TileCoord::new(x, y)).is_some())
            })
        {
            return Err(EconomyError::InvalidFootprint);
        }
        let (mut land, mut water_tiles) = (false, false);
        for y in footprint.min.y..footprint.max.y {
            for x in footprint.min.x..footprint.max.x {
                let tile = TileCoord::new(x, y);
                // Water kind and walk data, never a composed tile.
                let water = generator
                    .water_at_with_cancel(tile, &|| false)
                    .map_err(GameWorldError::Environment)?
                    .ok_or(EconomyError::InvalidFootprint)?;
                let wet = navigable(water);
                if self.building_at_for(player, tile).is_some()
                    || overlay.blocks_tile(tile)
                    || (!wet
                        && !generator
                            .walk_at_with_cancel(tile, &|| false)
                            .map_err(GameWorldError::Environment)?
                            .is_some_and(|cell| cell.passable))
                    || generator
                        .object_at_with_cancel(tile, &|| false)
                        .map_err(GameWorldError::Environment)?
                        .is_some_and(|n| overlay.blocks_node(n))
                {
                    return Err(EconomyError::InvalidFootprint);
                }
                water_tiles |= wet;
                land |= !wet && water == WaterKind::None;
            }
        }
        if land && water_tiles {
            Ok(())
        } else {
            Err(EconomyError::InvalidFootprint)
        }
    }

    /// A Fish Trap stands entirely on navigable water, clear of buildings and
    /// other deck blockers. Ships may be inside it: they are its builders.
    fn validate_fish_trap_placement(
        &self,
        player: PlayerId,
        footprint: TileRect,
    ) -> Result<(), EconomyError> {
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return Err(EconomyError::InvalidFootprint);
        };
        if !footprint.valid(self.config.width_tiles, self.config.height_tiles) {
            return Err(EconomyError::InvalidFootprint);
        }
        for y in footprint.min.y..footprint.max.y {
            for x in footprint.min.x..footprint.max.x {
                let tile = TileCoord::new(x, y);
                let water = generator
                    .water_at_with_cancel(tile, &|| false)
                    .map_err(GameWorldError::Environment)?
                    .ok_or(EconomyError::InvalidFootprint)?;
                if !navigable(water)
                    || self.building_at_for(player, tile).is_some()
                    || self.economy.blocked_tiles.contains(&tile)
                    || overlay.blocks_tile(tile)
                    || overlay.bridge_connections(tile).is_some()
                {
                    return Err(EconomyError::InvalidFootprint);
                }
            }
        }
        Ok(())
    }

    pub(crate) fn unit_tile_passable(
        &self,
        kind: UnitKind,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        if matches!(self.terrain, Terrain::Uniform(_)) {
            return if kind.is_naval() {
                Ok(false)
            } else {
                self.terrain
                    .passable_with_cancel(tile, self.config, cancelled)
            };
        }
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        if !kind.is_naval() {
            return Ok(self
                .land_sample(tile, cancelled)?
                .is_some_and(|cell| cell.open()));
        }
        let cache = &self.economy.water_ground;
        if let Some(known) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(tile) {
            return Ok(known);
        }
        // Compute outside the lock: terrain reads can fail and parallel
        // proposals may independently derive the same immutable answer.
        let passable = self.naval_tile_wet(tile, cancelled)?;
        cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(tile, passable);
        Ok(passable)
    }

    /// Kept out of line so the land path, hot in movement sweeps, stays small.
    ///
    /// Ships need water and mutable blockers only. Resources and trees are
    /// generated on dry land alone and fish never block, so no resource node
    /// can block a wet tile: no navigation snapshot, landscape composition or
    /// elevation page is consulted, cold or warm.
    #[inline(never)]
    fn naval_tile_wet(
        &self,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return Ok(false);
        };
        match generator.water_at_with_cancel(tile, cancelled)? {
            Some(water) => Ok(navigable(water)
                && !overlay.blocks_tile(tile)
                && overlay.bridge_connections(tile).is_none()),
            None => Ok(false),
        }
    }

    pub(crate) fn gather_capacity(&self, unit: &crate::GameUnit, farmer: bool) -> u16 {
        if unit.kind == UnitKind::FishingShip {
            crate::civilisation::GatherSource::FishingShip
                .base_capacity()
                .saturating_add(self.fishing_carry(unit.player))
        } else {
            let researched = self.player_economy(unit.player).map_or(0, |p| p.researched);
            self.research_rules(unit.player).carry_capacity(
                researched,
                crate::VILLAGE_RULES.villager_capacity,
                farmer,
            )
        }
    }

    pub(super) fn gather_task_capacity(
        &self,
        unit: &crate::GameUnit,
        task: &super::GatherTask,
    ) -> u16 {
        let source = task.gather_source(unit.kind);
        let bonus = self.civilisation_gather_carry(unit.player, source);
        let large_game = task.carcass_kind.is_some_and(crate::AnimalKind::huntable);
        if bonus == 0 && !large_game {
            return self.gather_capacity(unit, task.farm.is_some());
        }
        let player = unit.player;
        if unit.kind == UnitKind::FishingShip {
            return source
                .base_capacity()
                .saturating_add_signed(bonus)
                .max(1)
                .saturating_add(self.fishing_carry(player));
        }
        let base = if large_game {
            source.base_capacity()
        } else {
            crate::VILLAGE_RULES.villager_capacity
        };
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        self.research_rules(player).carry_capacity(
            researched,
            base.saturating_add_signed(bonus).max(1),
            task.farm.is_some(),
        )
    }

    fn fishing_carry(&self, player: aoe_core::PlayerId) -> u16 {
        let mask = self.player_economy(player).map_or(0, |p| p.researched);
        self.research_rules(player)
            .outcomes(mask)
            .fold(0_u16, |n, outcome| match outcome {
                crate::TechEffect::VillagerEconomy { fish_carry, .. } => {
                    n.saturating_add(fish_carry)
                }
                _ => n,
            })
    }

    pub(crate) fn fishing_ship_percent(&self, player: aoe_core::PlayerId) -> u64 {
        let mask = self.player_economy(player).map_or(0, |p| p.researched);
        self.research_rules(player)
            .outcomes(mask)
            .fold(10_000_u64, |rate, outcome| match outcome {
                crate::TechEffect::VillagerEconomy { fishing, .. } => {
                    rate.saturating_mul(u64::from(fishing)) / 10_000
                }
                _ => rate,
            })
            / 100
    }

    pub(crate) fn fish_object(&self, id: u64) -> Option<ObjectKind> {
        let Terrain::Map { generator, .. } = &self.terrain else {
            return None;
        };
        generator
            .resource_by_id(id)
            .map(|n| n.object)
            .filter(|o| matches!(o, ObjectKind::ShoreFish | ObjectKind::DeepFish))
    }
}

pub(super) fn navigable(water: WaterKind) -> bool {
    water != WaterKind::None
}
