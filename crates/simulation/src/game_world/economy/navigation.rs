//! Uniform villages feed occupancy into the same retained route planner as maps.
use crate::{GameWorld, Terrain};
use aoe_core::{TileCoord, WorldConfig};
use aoe_map::{
    EnvironmentPageError, ResourceOverlay, RoutePlanner, RoutePlannerPoll, RouteTerrain,
};

#[path = "navigation/preparation.rs"]
mod preparation;
#[path = "navigation/roads.rs"]
mod roads;
struct UniformNavigation<'a> {
    config: WorldConfig,
    player: aoe_core::PlayerId,
    world: &'a GameWorld,
}

impl UniformNavigation<'_> {
    fn passable(&self, tile: TileCoord) -> bool {
        tile.x >= 0
            && tile.y >= 0
            && tile.x < self.config.width_tiles
            && tile.y < self.config.height_tiles
            && self.world.route_tile_admitted(self.player, tile)
    }
}

impl RouteTerrain for UniformNavigation<'_> {
    fn route_walkable(
        &self,
        _: &ResourceOverlay,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        Ok(self.passable(tile))
    }

    fn route_edge_clear(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        Ok(self.passable(from) && self.passable(to))
    }

    fn route_step_cost(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<u32, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        Ok(if from.x == to.x || from.y == to.y {
            1024
        } else {
            1448
        })
    }
}

impl GameWorld {
    /// A closed completed gate is a legal destination for its owner: approaching
    /// opens it. Collision remains closed until that approach actually happens.
    pub(crate) fn gate_allows_approach(&self, player: aoe_core::PlayerId, tile: TileCoord) -> bool {
        self.building_at_tile(tile)
            .and_then(|id| self.building(id))
            .is_some_and(|b| {
                b.kind.is_gate()
                    && b.is_complete()
                    && !b.gate_locked
                    && (b.player == player || b.gate_open)
            })
    }

    /// An unlocked, complete gate of `player`'s own, open or closed. Management
    /// zones read this rather than the open state: an enemy gate opens only
    /// while its owner's units pass, and following it rebuilt every other
    /// player's zones around it on each toggle (#978).
    pub(crate) fn gate_admits_owner(&self, player: aoe_core::PlayerId, tile: TileCoord) -> bool {
        self.building_at_tile(tile)
            .and_then(|id| self.building(id))
            .is_some_and(|b| {
                b.kind.is_gate() && b.is_complete() && !b.gate_locked && b.player == player
            })
    }

    /// The blocked tiles round `tile` as `player`'s units meet them on their
    /// way: a closed gate of their own opens for them (#999).
    pub(crate) fn blocked_round(&self, player: aoe_core::PlayerId, tile: TileCoord) -> u16 {
        let mut mask = self.economy.blocked_tiles.neighborhood(tile);
        if mask == 0 || self.economy.gates.is_empty() {
            return mask;
        }
        for bit in 0..9 {
            let at = TileCoord::new(tile.x - 1 + bit % 3, tile.y - 1 + bit / 3);
            if mask & (1 << bit) != 0
                && self.economy.gate_tiles.contains_key(&at)
                && self.gate_admits_owner(player, at)
            {
                mask &= !(1 << bit);
            }
        }
        mask
    }

    /// Bounded, rotating immutable cache hints for an adapter-owned worker.
    /// Reading hints never changes authoritative scheduling or budgets.
    pub fn navigation_preparation_tiles(&self, limit: usize) -> Vec<TileCoord> {
        let mut tiles = Vec::new();
        let count = self.active_movers.len();
        if count == 0 {
            return tiles;
        }
        let start = (self.tick.0 % count as u64) as usize;
        let rotated = self.active_movers.iter().skip(start);
        for id in rotated
            .chain(self.active_movers.iter())
            .take(count.min(limit))
        {
            let Some(&index) = self.lookup.get(&id) else {
                continue;
            };
            let unit = &self.units[index];
            tiles.push(unit.state.position.tile_floor());
            tiles.extend(
                unit.route
                    .iter()
                    .take(2)
                    .copied()
                    .map(aoe_core::WorldPosition::tile_floor),
            );
            if let Some(planner) = &unit.planner {
                tiles.extend(planner.preparation_tiles());
            }
            if tiles.len() >= limit {
                tiles.truncate(limit);
                break;
            }
        }
        tiles
    }

    /// Attach an adapter-owned profiler without changing authoritative state.
    pub fn set_planning_probe(&mut self, probe: std::sync::Arc<dyn crate::PlanningProbe>) {
        self.planning_probe = Some(probe);
    }

    pub(crate) fn measure_planning(
        &self,
    ) -> Option<crate::game_world::route_scheduler::PlanningMeasurement<'_>> {
        self.planning_probe.as_ref().map(|probe| {
            probe.begin();
            crate::game_world::route_scheduler::PlanningMeasurement(probe.as_ref())
        })
    }

    /// Prepare the immutable map hierarchy before starting the tick clock.
    pub fn prepare_navigation(
        &self,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), EnvironmentPageError> {
        if let Terrain::Map { generator, overlay } = &self.terrain {
            generator.prepare_navigation(overlay, cancelled)?;
        }
        Ok(())
    }

    /// Player-specific planning admission; a locked gate blocks even while
    /// physically held open. Other buildings retain their collision footprint.
    pub(crate) fn route_tile_admitted(&self, player: aoe_core::PlayerId, tile: TileCoord) -> bool {
        let blocked = self.economy.blocked_tiles.contains(&tile);
        if !blocked && self.economy.open_gates.is_empty() {
            return true;
        }
        if self.is_gate_tile(tile) {
            return self.gate_allows_approach(player, tile);
        }
        !blocked
    }

    fn is_gate_tile(&self, tile: TileCoord) -> bool {
        // The kind alone: no timer projection can change it.
        self.building_at_tile(tile)
            .and_then(|id| self.economy.buildings.get(&id))
            .is_some_and(|b| b.kind.is_gate())
    }

    /// Admission on map terrain, where the overlay already carries every
    /// building's collision: only a gate tile needs the per-player rule, so a
    /// world without gates pays one emptiness check.
    pub(crate) fn gate_tile_admitted(&self, player: aoe_core::PlayerId, tile: TileCoord) -> bool {
        self.economy.gates.is_empty()
            || !self.is_gate_tile(tile)
            || self.gate_allows_approach(player, tile)
    }

    /// Whether a road could beat the straight line between two tiles.
    pub(crate) fn roads_near(&self, from: TileCoord, to: TileCoord) -> bool {
        roads::roads_near(&self.economy.roads, from, to, 1)
    }

    /// Opens a finished road to routes. Ways kept from before it stood are
    /// planned again where it could now save time.
    pub(crate) fn road_finished(&mut self, tile: TileCoord) {
        if self.economy.roads.insert(tile) {
            self.economy.army_ground_version += 1;
            self.navigation_cache
                .forget(|from, to| roads::near_enough(tile, from, to));
        }
    }

    pub(crate) fn has_route_navigation(&self) -> bool {
        self.terrain.has_map_navigation()
            || !self.economy.blocked_tiles.is_empty()
            || !self.economy.gates.is_empty()
    }

    /// `player`'s planner's directed edge test, with one terrain view for
    /// every call (route_scheduler/fields.rs descents).
    pub(crate) fn route_edges(
        &self,
        player: aoe_core::PlayerId,
    ) -> Option<impl Fn(TileCoord, (i32, i32)) -> bool + '_> {
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return None;
        };
        Some(move |from: TileCoord, offset: (i32, i32)| {
            let terrain = preparation::PlayerMap {
                generator,
                world: self,
                player,
                shared: true,
                march: false,
            };
            aoe_map::route_neighbor_clear(&terrain, overlay, from, offset, &|| false)
                .unwrap_or(false)
        })
    }

    pub(crate) fn route_origin_pocket(
        &self,
        kind: crate::UnitKind,
        origin: TileCoord,
        player: aoe_core::PlayerId,
    ) -> Result<Option<aoe_map::RouteOriginPocket>, EnvironmentPageError> {
        if kind.is_naval() {
            return aoe_map::RouteOriginPocket::build(
                &super::fishing::navigation::NavalNavigation::new(self),
                ResourceOverlay::empty(),
                origin,
                &|| false,
            );
        }
        match &self.terrain {
            Terrain::Map { generator, overlay } => aoe_map::RouteOriginPocket::build(
                &preparation::PlayerMap {
                    generator,
                    world: self,
                    player,
                    shared: true,
                    march: false,
                },
                overlay,
                origin,
                &|| false,
            ),
            Terrain::Uniform(_) => aoe_map::RouteOriginPocket::build(
                &UniformNavigation {
                    config: self.config,
                    player,
                    world: self,
                },
                ResourceOverlay::empty(),
                origin,
                &|| false,
            ),
        }
    }

    /// Short trips pay for precise corners and approach costs. For an
    /// entire march keep the same routing policy across all continuations,
    /// even as its final leg comes within a chunk of the destination.
    pub(crate) fn local_approach(&self, planner: &RoutePlanner) -> bool {
        let a = planner.origin();
        let b = planner.destination();
        a.x.abs_diff(b.x).max(a.y.abs_diff(b.y))
            <= self
                .formations
                .approach_tiles
                .unwrap_or(aoe_map::CHUNK_TILES as u32)
    }

    pub fn set_local_approach(&mut self, tiles: u32) {
        self.formations.approach_tiles = Some(tiles);
    }

    /// Travel between army objectives uses the shared corridor graph, even
    /// when a player directs it. Terrain, gates and buildings are checked at
    /// every step. Choose from immutable endpoints, never from camera state:
    /// changing strategy while a planner is suspended breaks reconstruction.
    fn march_route(
        &self,
        planner: &RoutePlanner,
        kind: crate::UnitKind,
        player: aoe_core::PlayerId,
    ) -> bool {
        if self.vision.human_seats.is_empty() {
            return false;
        }
        let from = planner.origin();
        let to = planner.destination();
        let distance = from.x.abs_diff(to.x).max(from.y.abs_diff(to.y));
        if kind.needs_food_upkeep() && !kind.is_trader() && !kind.is_councillor() {
            // Even three tiles can be a long detour around a sealed wall.
            // Use the short bend and the corridor up to the last two tiles.
            return distance >= 3;
        }
        // A civilian crossing a province can follow the same portals and
        // roads as a soldier. Keep close work on the local planner, including
        // the precise approach between a villager and a nearby job.
        if kind == crate::UnitKind::Villager || kind.is_trader() {
            return distance > 12;
        }
        !self.vision.human_seats.contains(&player) && !self.local_approach(planner)
    }

    pub(crate) fn poll_world_route_planner(
        &self,
        planner: &mut RoutePlanner,
        budget: u32,
        cancelled: &dyn Fn() -> bool,
        kind: crate::UnitKind,
        player: aoe_core::PlayerId,
    ) -> RoutePlannerPoll {
        let _measurement = self.measure_planning();
        if kind.is_naval() {
            self.chart_course(planner);
            return planner.poll(
                &super::fishing::navigation::NavalNavigation::new(self),
                ResourceOverlay::empty(),
                budget,
                cancelled,
            );
        }
        match &self.terrain {
            Terrain::Map { generator, overlay } => planner.poll(
                &preparation::PlayerMap {
                    generator,
                    world: self,
                    player,
                    shared: true,
                    march: self.march_route(planner, kind, player),
                },
                overlay,
                budget,
                cancelled,
            ),
            Terrain::Uniform(_) => planner.poll(
                &UniformNavigation {
                    config: self.config,
                    player,
                    world: self,
                },
                ResourceOverlay::empty(),
                budget,
                cancelled,
            ),
        }
    }

    /// Plans the leg after the one being walked with `budget` work.
    pub(crate) fn plan_world_route_ahead(
        &self,
        planner: &mut RoutePlanner,
        budget: u32,
        kind: crate::UnitKind,
        player: aoe_core::PlayerId,
    ) {
        if kind.is_naval() {
            planner.plan_ahead(
                &super::fishing::navigation::NavalNavigation::new(self),
                ResourceOverlay::empty(),
                budget,
                &|| false,
            );
            return;
        }
        match &self.terrain {
            Terrain::Map { generator, overlay } => planner.plan_ahead(
                &preparation::PlayerMap {
                    generator,
                    world: self,
                    player,
                    shared: true,
                    march: self.march_route(planner, kind, player),
                },
                overlay,
                budget,
                &|| false,
            ),
            Terrain::Uniform(_) => planner.plan_ahead(
                &UniformNavigation {
                    config: self.config,
                    player,
                    world: self,
                },
                ResourceOverlay::empty(),
                budget,
                &|| false,
            ),
        }
    }
    /// Polls `planner` with `budget` work. Spends no tick budget or counter,
    /// so a probe never changes the simulation.
    pub fn probe_route_poll(
        &self,
        planner: &mut RoutePlanner,
        budget: u32,
        kind: crate::UnitKind,
        player: aoe_core::PlayerId,
    ) -> RoutePlannerPoll {
        if let Terrain::Map { generator, overlay } = &self.terrain
            && !kind.is_naval()
        {
            planner.poll(
                &preparation::PlayerMap {
                    generator,
                    world: self,
                    player,
                    shared: false,
                    march: false,
                },
                overlay,
                budget,
                &|| false,
            )
        } else {
            self.poll_world_route_planner(planner, budget, &|| false, kind, player)
        }
    }
}

impl GameWorld {
    /// Ask the march planner for a faster road. The caller must still check
    /// the walk to the first road tile and from the last one.
    pub(super) fn army_road(
        &self,
        player: aoe_core::PlayerId,
        from: TileCoord,
        to: TileCoord,
        walk: u64,
    ) -> Option<aoe_map::RoadWay> {
        if !roads::roads_near(&self.economy.roads, from, to, roads::DETOUR) {
            return None;
        }
        let edges = self.route_edges(player);
        roads::RoadSearch {
            roads: &self.economy.roads,
            from,
            to,
            clear: &|a, b| {
                edges.as_ref().map_or_else(
                    || {
                        self.route_tile_admitted(player, a)
                            && self.route_tile_admitted(player, b)
                            && self.route_tile_admitted(player, TileCoord::new(a.x, b.y))
                            && self.route_tile_admitted(player, TileCoord::new(b.x, a.y))
                    },
                    |step| step(a, (b.x - a.x, b.y - a.y)),
                )
            },
        }
        .way(walk)
        .0
    }
}
