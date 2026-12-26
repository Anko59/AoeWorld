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
