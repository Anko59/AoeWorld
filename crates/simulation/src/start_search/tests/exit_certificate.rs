use super::*;

#[test]
fn a_usable_island_can_start_without_the_preferred_long_exit() {
    let config = WorldConfig::new(512, 512, Seed(1)).expect("config");
    let center = TileCoord::new(255, 255);
    // Four central source cells cover a roughly 33-tile land island in ocean.
    // Its component exceeds 256 tiles, but no point can reach 64 tiles away.
    // A power-of-two axis has a complete 32/16/8/4/2/1 verified mip chain.
    let mut coverage = vec![100; 32 * 32];
    for y in 15..=16 {
        for x in 15..=16 {
            coverage[y * 32 + x] = 0;
        }
    }
    let terrain = Terrain::Map {
        generator: flat_temperate_generator_with_water_field(32, coverage),
        overlay: ResourceOverlay::default(),
    };
    let mut cache = StartPassabilityCache::new(&terrain, config, &|| false);
    assert!(clear_starting_area(&mut cache, center).expect("footprint"));
    assert!(
        cache
            .reaches_required_tiles(center)
            .expect("reachable component")
    );
    assert!(
        !cache
            .reaches_exit(center)
            .expect("isolated source component")
    );
    assert!(cache.exit_visits <= START_EXIT_VISITS);
    assert!(cache.exit_chunks.len() <= START_SEARCH_CHUNKS);
    assert!(matches!(
        terrain.search_start_checked(config, 64, || false),
        Ok(StartSearchResult::Found(_))
    ));
}
