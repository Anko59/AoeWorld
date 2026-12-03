use super::*;
use aoe_core::{PlayerId, WorldPosition};
use aoe_map::{MapPackage, MapRequest};
use aoe_simulation::StartSearchResult;

#[test]
fn startup_warms_only_the_village_neighbourhood_and_preserves_authoritative_state() {
    let package = MapPackage::new(1, MapRequest::default(), Vec::new()).unwrap();
    let mut world = GameWorld::from_map(package).unwrap();
    let StartSearchResult::Found(tile) = world
        .terrain()
        .search_start_checked(world.config(), 64, || false)
        .unwrap()
    else {
        panic!("a starting tile");
    };
    let unit = world
        .spawn_unit(PlayerId(0), WorldPosition::from_tile_center(tile).unwrap())
        .unwrap();
    let before = world.canonical_hash();
    let count = prepare(&world, &[unit], &|| false).unwrap();
    assert!((1..=9).contains(&count));
    let Terrain::Map { generator, .. } = world.terrain() else {
        unreachable!()
    };
    assert_eq!(generator.walk_cache_usage().1, count);
    assert!(generator.walk_chunk_resident(tile.x.div_euclid(32), tile.y.div_euclid(32)));
    assert_eq!(
        world.canonical_hash(),
        before,
        "warmup changed replay state"
    );
    assert_eq!(
        prepare(&world, &[unit], &|| true),
        Err(GameWorldError::Environment(
            aoe_map::EnvironmentPageError::Cancelled
        ))
    );
    assert_eq!(world.canonical_hash(), before);
}
