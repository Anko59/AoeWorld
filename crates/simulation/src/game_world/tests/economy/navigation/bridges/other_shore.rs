//! On a prepared map the other shore is known without a search (#2434).
use super::*;

#[test]
fn the_other_shore_costs_no_search_and_is_reached_once_a_bridge_stands() {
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
    let (mut world, worker) = setup_world(world, true);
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
