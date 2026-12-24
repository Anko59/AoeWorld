use crate::game_world::IdMap;
use crate::{
    GameWorld, GameWorldError, Terrain, movement_speed::cavalry_config,
    navigation_cache::NavigationCache,
};
use aoe_core::{Seed, Tick, WorldConfig};
use aoe_map::EnvironmentPageProvider;
use aoe_map::{ElevationPage, HistoricalLandUsePage, MapPackage, PotentialBiomePage, WaterPage};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

impl GameWorld {
    /// Build a fresh world with local coordinates over a rectangle of a source map.
    pub fn from_map_cut(
        package: MapPackage,
        provider: Option<Arc<dyn EnvironmentPageProvider>>,
        rect: aoe_core::TileRect,
    ) -> Result<Self, GameWorldError> {
        let source = match provider {
            Some(p) => package
                .generator_with_page_provider(p)
                .map_err(|_| GameWorldError::InvalidTerrain)?,
            None if package.environment.samples_per_axis == 0 => package.generator(),
            None => return Err(GameWorldError::InvalidTerrain),
        };
        let generator = source.cut(rect).map_err(GameWorldError::Environment)?;
        let config = cavalry_config(WorldConfig::new(
            rect.width(),
            rect.height(),
            Seed(package.request.seed),
        )?);
        Ok(Self::new_map(
            config,
            Terrain::Map {
                generator,
                overlay: Default::default(),
            },
        ))
    }

    pub fn from_map(package: MapPackage) -> Result<Self, GameWorldError> {
        let width = i32::try_from(package.estimate.tiles_per_side)
            .map_err(|_| GameWorldError::InvalidPosition)?;
        let config = cavalry_config(WorldConfig::new(width, width, Seed(package.request.seed))?);
        Ok(Self::new_map(config, Terrain::from_package(&package)))
    }

    fn new_map(config: WorldConfig, terrain: Terrain) -> Self {
        Self {
            statistics: None,
            waste: Default::default(),
            clearance: Default::default(),
            terrain,
            config,
            tick: Tick(0),
            next_entity_id: 0,
            economy: Default::default(),
            combat: Default::default(),
            diplomacy: Default::default(),
            wildlife: Default::default(),
            relics: Default::default(),
            vision: Default::default(),
            ranks: Default::default(),
            units: Default::default(),
            unit_changes: Vec::new(),
            lookup: crate::game_world::UnitIndex::new(),
            chunks: crate::game_world::ChunkBuckets::default(),
            route_sleepers: Default::default(),
            rides: Default::default(),
            agenda: Default::default(),
            ride_refusals: Default::default(),
            route_guides: Default::default(),
            portal_answers: Default::default(),
            restored_routes: Default::default(),
            saved_route: None,
            active_movers: crate::game_world::IdSet::default(),
            movement_scratch: Default::default(),
            yields: Default::default(),
            work_approach_clearance: None,
            melee_traffic_clearance: None,
            collisions: Default::default(),
            move_queues: IdMap::new(),
            waypoint_order: 0,
            formations: crate::game_world::formation::Formations::new(),
            destinations: Default::default(),
            idle_spacing: Default::default(),
            passes: Default::default(),
            collision_subscribers: Default::default(),
            planning_budget: None,
            fast_route_budget: None,
            navigation_cache: NavigationCache::default(),
            regions: std::sync::Mutex::new(std::array::from_fn(|_| None)),
            resource_chunks: Mutex::new(Default::default()),
            planning_cursor: 0,
            active_planner_count: 0,
            active_route_searches: 0,
            partial_kits: 0,
            route_slots: BTreeMap::new(),
            group_work: Default::default(),
            order_diagnostics: Default::default(),
            route_metrics: Default::default(),
            planning_probe: None,
        }
    }

    /// Removes loose rock piles from this world's terrain. Fixtures that place
    /// buildings and units at hand-picked offsets assume open ground.
    pub fn without_loose_rocks(mut self) -> Self {
        if let Terrain::Map { generator, .. } = &mut self.terrain {
            *generator = generator.clone().without_loose_rocks();
        }
        self
    }

    pub fn from_prepared_map(
        package: MapPackage,
        elevation_pages: Vec<ElevationPage>,
        water_pages: Vec<WaterPage>,
        vegetation_pages: Vec<PotentialBiomePage>,
        land_use_pages: Vec<HistoricalLandUsePage>,
    ) -> Result<Self, GameWorldError> {
        let width = i32::try_from(package.estimate.tiles_per_side)
            .map_err(|_| GameWorldError::InvalidPosition)?;
        let config = cavalry_config(WorldConfig::new(width, width, Seed(package.request.seed))?);
        Ok(Self {
            statistics: None,
            waste: Default::default(),
            clearance: Default::default(),
            terrain: Terrain::from_prepared_package(
                &package,
                elevation_pages,
                water_pages,
                vegetation_pages,
                land_use_pages,
            )
            .map_err(|_| GameWorldError::InvalidTerrain)?,
            config,
            tick: Tick(0),
            next_entity_id: 0,
            economy: Default::default(),
            combat: Default::default(),
            diplomacy: Default::default(),
            wildlife: Default::default(),
            relics: Default::default(),
            vision: Default::default(),
            ranks: Default::default(),
            units: Default::default(),
            unit_changes: Vec::new(),
            lookup: crate::game_world::UnitIndex::new(),
            chunks: crate::game_world::ChunkBuckets::default(),
            route_sleepers: Default::default(),
            rides: Default::default(),
            agenda: Default::default(),
            ride_refusals: Default::default(),
            route_guides: Default::default(),
            portal_answers: Default::default(),
            restored_routes: Default::default(),
            saved_route: None,
            active_movers: crate::game_world::IdSet::default(),
            movement_scratch: Default::default(),
            yields: Default::default(),
            work_approach_clearance: None,
            melee_traffic_clearance: None,
            collisions: Default::default(),
            move_queues: IdMap::new(),
            waypoint_order: 0,
            formations: crate::game_world::formation::Formations::new(),
            destinations: Default::default(),
            idle_spacing: Default::default(),
            passes: Default::default(),
            collision_subscribers: Default::default(),
            planning_budget: None,
            fast_route_budget: None,
            navigation_cache: NavigationCache::default(),
            regions: std::sync::Mutex::new(std::array::from_fn(|_| None)),
            resource_chunks: Mutex::new(Default::default()),
            planning_cursor: 0,
            active_planner_count: 0,
            active_route_searches: 0,
            partial_kits: 0,
            route_slots: BTreeMap::new(),
            group_work: Default::default(),
            order_diagnostics: Default::default(),
            route_metrics: Default::default(),
            planning_probe: None,
        })
    }

    pub fn from_page_provider(
        package: MapPackage,
        provider: Arc<dyn EnvironmentPageProvider>,
    ) -> Result<Self, GameWorldError> {
        let width = i32::try_from(package.estimate.tiles_per_side)
            .map_err(|_| GameWorldError::InvalidPosition)?;
        let config = cavalry_config(WorldConfig::new(width, width, Seed(package.request.seed))?);
        Ok(Self {
            statistics: None,
            waste: Default::default(),
            clearance: Default::default(),
            terrain: Terrain::from_page_provider(&package, provider)
                .map_err(|_| GameWorldError::InvalidTerrain)?,
            config,
            tick: Tick(0),
            next_entity_id: 0,
            economy: Default::default(),
            combat: Default::default(),
            diplomacy: Default::default(),
            wildlife: Default::default(),
            relics: Default::default(),
            vision: Default::default(),
            ranks: Default::default(),
            units: Default::default(),
            unit_changes: Vec::new(),
            lookup: crate::game_world::UnitIndex::new(),
            chunks: crate::game_world::ChunkBuckets::default(),
            route_sleepers: Default::default(),
            rides: Default::default(),
            agenda: Default::default(),
            ride_refusals: Default::default(),
            route_guides: Default::default(),
            portal_answers: Default::default(),
            restored_routes: Default::default(),
            saved_route: None,
            active_movers: crate::game_world::IdSet::default(),
            movement_scratch: Default::default(),
            yields: Default::default(),
            work_approach_clearance: None,
            melee_traffic_clearance: None,
            collisions: Default::default(),
            move_queues: IdMap::new(),
            waypoint_order: 0,
            formations: crate::game_world::formation::Formations::new(),
            destinations: Default::default(),
            idle_spacing: Default::default(),
            passes: Default::default(),
            collision_subscribers: Default::default(),
            planning_budget: None,
            fast_route_budget: None,
            navigation_cache: NavigationCache::default(),
            regions: std::sync::Mutex::new(std::array::from_fn(|_| None)),
            resource_chunks: Mutex::new(Default::default()),
            planning_cursor: 0,
            active_planner_count: 0,
            active_route_searches: 0,
            partial_kits: 0,
            route_slots: BTreeMap::new(),
            group_work: Default::default(),
            order_diagnostics: Default::default(),
            route_metrics: Default::default(),
            planning_probe: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepared_map_constructor_builds_the_same_bounded_world_as_a_package() {
        let package =
            MapPackage::new(1, aoe_map::MapRequest::default(), Vec::new()).expect("package");
        let world =
            GameWorld::from_prepared_map(package, Vec::new(), Vec::new(), Vec::new(), Vec::new())
                .expect("prepared world");
        assert!(world.terrain().has_map_navigation());
        assert_eq!(world.config().width_tiles, world.config().height_tiles);
    }
}
