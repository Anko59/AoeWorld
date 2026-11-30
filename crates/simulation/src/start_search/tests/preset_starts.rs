use super::*;

#[test]
fn flat_country_keeps_the_certified_center_with_bounded_work() {
    let config = WorldConfig::new(50_000, 50_000, Seed(1)).unwrap();
    let terrain = Terrain::Map {
        generator: landscape_fixture_width(50_000, 1, vec![0], |_, _| 0, 27),
        overlay: ResourceOverlay::default(),
    };
    let work = std::cell::Cell::new(0_u32);
    let result = terrain.search_start_checked(config, 64, || {
        work.set(work.get() + 1);
        work.get() > 2_000_000
    });
    assert_eq!(
        result,
        Ok(StartSearchResult::Found(TileCoord::new(24_999, 24_999))),
        "after {} checks",
        work.get()
    );
    assert!(work.get() <= 2_000_000);
}

#[test]
fn an_existing_starting_kit_does_not_move_the_geographic_start_on_reopen() {
    let config = WorldConfig::new(512, 512, Seed(1)).unwrap();
    let mut world = crate::GameWorld::new(config).unwrap();
    world.terrain = Terrain::Map {
        generator: landscape_fixture(1, vec![0], |_, _| 0, 28),
        overlay: ResourceOverlay::default(),
    };
    let before = world.terrain.starting_tile(config).unwrap();
    world
        .initialize_village(aoe_core::PlayerId(0), before)
        .unwrap();
    assert_eq!(world.terrain.starting_tile(config), Some(before));
}

#[test]
fn a_large_forest_finds_its_off_lattice_opening_without_a_map_area_scan() {
    let config = WorldConfig::new(50_000, 50_000, Seed(1)).unwrap();
    let terrain = Terrain::Map {
        generator: landscape_fixture_width(50_000, 1, vec![0], |_, _| 0, 9),
        overlay: ResourceOverlay::default(),
    };
    let work = std::cell::Cell::new(0_u32);
    let result = terrain
        .search_start_checked(config, 64, || {
            work.set(work.get() + 1);
            work.get() > 10_000_000
        })
        .unwrap();
    assert!(
        matches!(result, StartSearchResult::Found(_)),
        "{result:?} after {} checks",
        work.get()
    );
}
