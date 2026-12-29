use super::*;
use aoe_map::{
    EnvironmentPage, EnvironmentPageError, EnvironmentPageKey, EnvironmentPageProvider, Ratio,
    RoutePlannerPoll,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Debug)]
struct ToggleProvider {
    fail: Arc<AtomicBool>,
    page: Arc<EnvironmentPage>,
}

impl EnvironmentPageProvider for ToggleProvider {
    fn page(
        &self,
        key: EnvironmentPageKey,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Arc<EnvironmentPage>, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        if self.fail.load(Ordering::Relaxed) {
            return Err(EnvironmentPageError::Unavailable);
        }
        (self.page.key() == key)
            .then_some(self.page.clone())
            .ok_or(EnvironmentPageError::Missing)
    }
}

fn flat_map_terrain() -> Terrain {
    let (mut environment, elevation, water, _) = far_orders::flat_pages(vec![0; 4], 0, vec![28; 4]);
    environment.vegetation = None;
    let generator = MapChunkGenerator::new([0; 32], 0, 64)
        .with_prepared_elevation(Ratio::new(1, 1).unwrap(), &environment, elevation)
        .unwrap()
        .with_prepared_water(&environment, water)
        .unwrap();
    clear_resources(generator)
}

fn toggle_provider_terrain() -> (Terrain, Arc<AtomicBool>) {
    let (mut environment, elevation, _, _) = far_orders::flat_pages(vec![0; 4], 0, vec![28; 4]);
    environment.vegetation = None;
    environment.water = None;
    let fail = Arc::new(AtomicBool::new(false));
    let provider = ToggleProvider {
        fail: fail.clone(),
        page: Arc::new(EnvironmentPage::Elevation(
            elevation.into_iter().next().unwrap(),
        )),
    };
    let generator = MapChunkGenerator::new([0; 32], 0, 64)
        .with_page_provider(
            Ratio::new(1, 1).expect("compression"),
            environment,
            Arc::new(provider),
        )
        .expect("provider terrain");
    (clear_resources(generator), fail)
}

fn clear_resources(generator: MapChunkGenerator) -> Terrain {
    let mut overlay = ResourceOverlay::default();
    for y in 0..64 {
        for x in 0..64 {
            let tile = TileCoord::new(x, y);
            if let Some(node) = generator.object_at(tile) {
                overlay
                    .deplete(&generator, node.id, node.initial_amount)
                    .expect("resource");
            }
        }
    }
    Terrain::Map { generator, overlay }
}

#[test]
fn resumed_provider_failure_is_a_typed_stopped_reason() {
    let config = WorldConfig::new(64, 64, Seed(0)).expect("config");
    let (mut terrain, fail) = toggle_provider_terrain();
    // Depleting the fixture's resources queried every tile. Resume the route
    // with fresh query caches so the provider outage reaches the planner.
    if let Terrain::Map { generator, .. } = &mut terrain {
        *generator = generator.fork_queries();
    }
    let mut world = GameWorld::new(config).expect("world");
    world.terrain = terrain;
    let origin = TileCoord::new(1, 1);
    // A chunk the first tick never read: cached chunks no longer ask the
    // provider, so the outage must hit terrain read for the first time.
    let destination = TileCoord::new(60, 1);
    let id = world
        .spawn_unit(
            PlayerId(0),
            WorldPosition::from_tile_center(origin).expect("origin"),
        )
        .expect("spawn");
    let index = world.lookup[&id];
    let origin_position = WorldPosition::from_tile_center(origin).expect("origin position");
    let destination_position =
        WorldPosition::from_tile_center(destination).expect("destination position");
    world.store_planner(index, Some(RoutePlanner::new(origin, destination, 4_096)));
    world.units[index].order = Some(MovementOrder {
        origin: origin_position,
        destination: destination_position,
        waypoint: origin_position,
        target_tile: destination,
        segment_length: 1,
        travelled: 1,
        speed_carry: 0,
    });
    world.units[index].state.moving = true;
    world.active_movers.insert(id);
    world.planning_budget = Some(1);

    world.advance();
    assert!(world.units[index].state.planning);
    assert_eq!(world.movement_failure(id), None);

    fail.store(true, Ordering::Relaxed);
    world.advance();
    assert_eq!(
        world.movement_failure(id),
        Some(GameWorldError::Environment(
            EnvironmentPageError::Unavailable
        ))
    );
    assert!(world.movement_order(id).is_none());
}

mod continuity_tests;
mod detours;
mod edge_origin;
#[path = "routes/fairness.rs"]
mod fairness;
mod freeze;
mod guides;
mod movement_ground;
mod owner_load;
mod regions;
mod saturation;
mod sleepers;
mod starvation;

#[test]
fn a_short_clear_trip_walks_straight_when_the_fast_budget_is_spent() {
    let config = WorldConfig::new(64, 64, Seed(0)).expect("config");
    let mut world = GameWorld::new(config).expect("world");
    world.terrain = flat_map_terrain();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).expect("tile");
    let near = world.spawn_unit(PlayerId(0), at(10, 10)).expect("spawn");
    let far = world.spawn_unit(PlayerId(0), at(10, 20)).expect("spawn");
    world.fast_route_budget = Some(0);
    assert!(world.issue_move(near, at(14, 12)).expect("short trip"));
    assert!(world.issue_move(far, at(60, 20)).expect("long trip"));
    let near = world.unit(near).expect("unit");
    assert!(!near.planning, "a short clear trip does not wait");
    assert_eq!(
        world.movement_order(near.id).expect("order").waypoint,
        at(14, 12)
    );
    assert!(
        world.unit(far).expect("unit").planning,
        "a long trip still waits"
    );
}
