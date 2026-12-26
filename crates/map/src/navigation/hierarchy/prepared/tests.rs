use super::*;

#[test]
fn prepared_destination_memo_has_a_fixed_entry_ceiling() {
    let atlas = Atlas {
        side: 1,
        overlay: ResourceOverlay::default(),
        destinations: Mutex::default(),
    };
    let component = ((0, 0), 1);
    let parents = [(component, None)].into_iter().collect();
    for at in 0..MAX_CACHED_CHUNKS + 3 {
        atlas.remember(
            &parents,
            Some(component),
            TileCoord::new(at as i32, 0),
            TileCoord::new(0, 0),
        );
    }
    assert_eq!(atlas.entry_count(), Some(MAX_CACHED_CHUNKS));
}

#[test]
fn only_a_direct_nearest_tile_query_fills_the_destination_cache() {
    let terrain = crate::navigation::long_routes_tests::flat_terrain_with_water_wall(128, -1, 0);
    let overlay = ResourceOverlay::default();
    let from = TileCoord::new(4, 17);
    let goal = TileCoord::new(116, 18);
    terrain.prepare_navigation(&overlay, &|| false).unwrap();
    let atlas = terrain.prepared_navigation(&overlay).unwrap();
    let mut resolution = terrain
        .navigation_resolution(&overlay, from, goal, &|| false)
        .unwrap()
        .unwrap();
    let mut budget = 32 * CHUNK_WORK;
    let found = resolution
        .poll(&terrain, &mut budget, None, &|| false)
        .unwrap();
    assert_eq!(found, Some(ResolutionOutcome::Destination(Some(goal))));
    assert_eq!(atlas.entry_count(), Some(0));
    let nearest = terrain
        .navigation_destination(&overlay, from, goal, &|| false)
        .unwrap();
    assert_eq!(nearest, Some(goal));
    assert!(atlas.entry_count().unwrap() > 0);
}

#[test]
fn one_poll_and_single_steps_reach_the_same_shore_at_the_same_cost() {
    let terrain = crate::navigation::long_routes_tests::flat_terrain_with_water_wall(256, -1, 0);
    let mut overlay = ResourceOverlay::default();
    overlay
        .add_footprint(aoe_core::TileRect::from_xywh(128, 0, 1, 256))
        .unwrap();
    let from = TileCoord::new(4, 17);
    let goal = TileCoord::new(220, 18);
    terrain.prepare_navigation(&overlay, &|| false).unwrap();
    let mut hot = terrain
        .navigation_resolution(&overlay, from, goal, &|| false)
        .unwrap()
        .unwrap();
    let mut cold = hot.clone();
    let limit = 128 * CHUNK_WORK;
    let mut left = limit;
    let found = hot.poll(&terrain, &mut left, None, &|| false).unwrap();
    let shore = TileCoord::new(127, 18);
    assert_eq!(found, Some(ResolutionOutcome::Destination(Some(shore))));
    let mut other = None;
    for _ in 0..limit - left {
        let mut one = 1;
        other = cold.poll(&terrain, &mut one, None, &|| false).unwrap();
        assert_eq!(one, 0);
    }
    assert_eq!(other, found);
    assert_eq!(cold, hot);
}
