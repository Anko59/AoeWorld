use super::*;

#[test]
fn movement_ground_reuses_tiles_across_kinds_and_ticks_without_terrain_reads() {
    use std::cell::Cell;
    let mut world = GameWorld::new(WorldConfig::new(64, 64, Seed(0)).unwrap()).unwrap();
    world.terrain = flat_map_terrain();
    let tile = TileCoord::new(20, 20);
    assert!(
        world
            .unit_tile_passable(crate::UnitKind::Villager, tile, &|| false)
            .unwrap()
    );
    for kind in [crate::UnitKind::Villager, crate::UnitKind::Militia] {
        let before = world.canonical_hash();
        let checks = Cell::new(0);
        assert!(
            world
                .unit_tile_passable(kind, tile, &|| {
                    checks.set(checks.get() + 1);
                    false
                })
                .unwrap()
        );
        assert_eq!(
            checks.get(),
            1,
            "warm movement ground must only check cancellation"
        );
        assert_eq!(
            world.canonical_hash(),
            before,
            "movement ground is derived state"
        );
        assert_eq!(
            world.unit_tile_passable(kind, tile, &|| true),
            Err(EnvironmentPageError::Cancelled)
        );
        world.tick.0 += 1;
    }
}
