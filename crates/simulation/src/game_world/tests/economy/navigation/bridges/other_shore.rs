//! On a prepared map the other shore is known without a search (#2434).
use super::*;

fn prepared_river() -> (GameWorld, EntityId) {
    let world = river_width(true, 30..34);
    let Terrain::Map { generator, .. } = &world.terrain else {
        panic!("map fixture")
    };
    let chunks = (0..2)
        .flat_map(|y| (0..2).map(move |x| (x, y)))
        .map(|(x, y)| generator.prepare_static_navigation_chunk(x, y, &|| false))
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    generator.install_static_navigation(chunks).unwrap();
    setup_world(world, true)
}

#[test]
fn the_other_shore_costs_no_search_and_is_reached_once_a_bridge_stands() {
    let (mut world, worker) = prepared_river();
    let (near, far) = (TileCoord::new(28, 20), TileCoord::new(36, 20));
    let ask = |world: &GameWorld| {
        let before = world.region_stats().searched;
        let reachable = world.land_reachable(PlayerId(0), LandBucket::Small, near, far);
        (reachable, world.region_stats().searched - before)
    };
    assert_eq!(ask(&world), (Ok(false), 0));
    let bridge = world
        .issue_build_bridge(
            PlayerId(0),
            &[worker],
            TileCoord::new(29, 20),
            TileCoord::new(34, 20),
            false,
        )
        .unwrap();
    advance(&mut world, 20 * 100);
    assert!(world.building(bridge).unwrap().is_complete());
    assert_eq!(ask(&world).0, Ok(true));
}

#[test]
fn a_march_prices_the_road_to_the_other_shore_only_once_the_bridge_is_open() {
    let (mut world, worker) = prepared_river();
    world.set_human_seats(&[PlayerId(1)]);
    for x in 4..=27 {
        world.road_finished(TileCoord::new(x, 20));
    }
    let road_work = |world: &GameWorld| {
        let mut planner = crate::game_world::route_scheduler::leg_planner(
            TileCoord::new(4, 20),
            TileCoord::new(56, 20),
        );
        let _ = world.poll_world_route_planner(
            &mut planner,
            8192,
            &|| false,
            UnitKind::Militia,
            PlayerId(0),
        );
        planner.road_work()
    };
    assert_eq!(road_work(&world), 0);
    let bridge = world
        .issue_build_bridge(
            PlayerId(0),
            &[worker],
            TileCoord::new(29, 20),
            TileCoord::new(34, 20),
            false,
        )
        .unwrap();
    advance(&mut world, 20 * 100);
    assert!(world.building(bridge).unwrap().is_complete());
    assert!(road_work(&world) > 0);
}
