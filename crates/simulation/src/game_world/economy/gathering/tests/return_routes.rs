//! A previously proven dead perimeter must not issue another route attempt.
use super::*;

fn fenced_source() -> (GameWorld, EntityId) {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(1)).unwrap()).unwrap();
    for y in 98..=102 {
        for x in 98..=102 {
            if x == 98 || x == 102 || y == 98 || y == 102 {
                world
                    .insert_building(
                        PlayerId(0),
                        crate::BuildingKind::PalisadeWall,
                        TileRect::from_xywh(x, y, 1, 1),
                        true,
                    )
                    .unwrap();
            }
        }
    }
    let worker = world
        .spawn_villager(PlayerId(0), position(TileCoord::new(100, 100)).unwrap())
        .unwrap();
    (world, worker)
}

#[test]
fn an_unavailable_region_is_not_a_sealed_work_site() {
    use std::sync::atomic::Ordering;
    let (terrain, fail) = crate::game_world::tests::routes::toggle_provider_terrain();
    let mut world = GameWorld::new(WorldConfig::new(64, 64, Seed(0)).unwrap()).unwrap();
    world.terrain = terrain;
    let worker = world
        .spawn_villager(PlayerId(0), position(TileCoord::new(4, 4)).unwrap())
        .unwrap();
    let spots = [position(TileCoord::new(60, 50)).unwrap()];
    if let Terrain::Map { generator, .. } = &mut world.terrain {
        *generator = generator.fork_queries();
    }
    fail.store(true, Ordering::Relaxed);
    assert!(matches!(
        world.approach_work_spots(worker, &spots, false),
        Err(EconomyError::Movement(GameWorldError::Environment(
            aoe_map::EnvironmentPageError::Unavailable
        )))
    ));
    fail.store(false, Ordering::Relaxed);
    world.approach_work_spots(worker, &spots, false).unwrap();
    assert_eq!(world.movement_order(worker).unwrap().destination, spots[0]);
}

#[test]
fn eight_sealed_queue_places_do_not_hide_the_open_far_side() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(1)).unwrap()).unwrap();
    let target = TileCoord::new(100, 100);
    // The west, north and south contacts are inside the walls. Only
    // (101, 100) opens to the outside, around the back of the site.
    for y in 98..=102 {
        for x in 98..=101 {
            if x == 98 || y == 98 || y == 102 || (x == 101 && y != 100) || (x, y) == (100, 100) {
                world
                    .insert_building(
                        PlayerId(0),
                        crate::BuildingKind::PalisadeWall,
                        TileRect::from_xywh(x, y, 1, 1),
                        true,
                    )
                    .unwrap();
            }
        }
    }
    let from = position(TileCoord::new(94, 100)).unwrap();
    let worker = world.spawn_villager(PlayerId(0), from).unwrap();
    let far = TileCoord::new(101, 100);
    let spots = world.static_work_positions(UnitKind::Villager, target);
    let mut points = spots.inner.clone();
    points.sort_unstable_by_key(|at| (at.x - from.x).pow(2) + (at.y - from.y).pow(2));
    assert_eq!(points.iter().position(|p| p.tile_floor() == far), Some(8));
    assert!(world.queue_resource_approach(worker, target));
    let order = world.movement_order(worker).unwrap();
    assert_eq!(order.destination.tile_floor(), far);
    assert_eq!(world.route_metrics.stuck, 0);
}

#[test]
fn a_returning_worker_skips_sealed_contacts_and_tries_again_after_an_opening() {
    let (mut world, worker) = fenced_source();
    let target = TileCoord::new(108, 100);
    let orders = world.route_metrics.orders;
    assert!(!world.economy.stewards.automatic);
    assert!(world.approach_resource(worker, target).is_err());
    assert!(!world.queue_resource_approach(worker, target));
    assert_eq!(world.route_metrics.orders, orders);
    let walls: Vec<_> = world.buildings().map(|b| b.id).collect();
    for wall in walls {
        world.remove_building(wall);
    }
    world.approach_resource(worker, target).unwrap();
    assert!(world.movement_order(worker).is_some());
}

#[test]
fn a_sealed_worker_checks_its_component_once_instead_of_routing_to_every_perimeter_tile() {
    let (mut normal, worker) = fenced_source();
    let (mut filtered, _) = fenced_source();
    let rect = TileRect::from_xywh(128, 128, 4, 4);
    for world in [&mut normal, &mut filtered] {
        world
            .insert_building(PlayerId(0), crate::BuildingKind::TownCenter, rect, true)
            .unwrap();
        let index = world.lookup[&worker];
        world.units[index].state.carried = Some(CarriedResource {
            kind: ResourceKind::Wood,
            amount: 10,
        });
    }
    let mut expected = fresh_task();
    let mut actual = expected.clone();
    let from = normal.unit(worker).unwrap().position.tile_floor();
    let mut tiles = perimeter(rect);
    tiles.sort_by_key(|tile| (distance_squared(from, *tile), tile.y, tile.x));
    // The ordinary movement API is the oracle for every candidate's rejection,
    // its work charge, and the final memo. The gatherer still remembers all
    // failed tiles in exactly that order before entering the same wait state.
    for &tile in &tiles {
        assert_eq!(
            normal.issue_task_move(worker, position(tile).unwrap()),
            Err(GameWorldError::Unreachable)
        );
        expected.failed_dropoffs.insert(tile);
    }
    expected.phase = GatherPhase::WaitingDropoff;
    expected.dropoff = None;
    expected.return_target = None;
    expected.retry_tick = normal.tick.0 + u64::from(normal.config.tick_hz);
    let index = normal.lookup[&worker];
    normal.units[index].state.task = UnitTask::Carrying;
    normal.refresh_spacing_order(worker);
    assert!(!filtered.begin_return(worker, &mut actual));
    assert_eq!(expected, actual);
    assert_eq!(normal.canonical_hash(), filtered.canonical_hash());
    // The region layer refuses every perimeter tile before any route (#978).
    assert_eq!(filtered.gather_work().return_routes, 0);
    assert_eq!(
        filtered.gather_work().return_known_unreachable,
        tiles.len() as u64
    );
}
