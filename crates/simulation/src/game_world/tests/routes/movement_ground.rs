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

#[test]
fn land_steps_match_direct_ground_across_a_corner_closing_and_reopening() {
    let mut world = GameWorld::new(WorldConfig::new(64, 64, Seed(0)).unwrap()).unwrap();
    world.terrain = flat_map_terrain();
    let area = aoe_core::TileRect::from_xywh(21, 20, 1, 1);
    let check = |world: &GameWorld| {
        let kind = crate::UnitKind::Militia;
        for x in 20..=22 {
            for y in 19..=21 {
                let from = TileCoord::new(x, y);
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        let to = TileCoord::new(x + dx, y + dy);
                        let expected = if from == to {
                            world
                                .terrain
                                .passable_with_cancel(to, world.config, &|| false)
                        } else {
                            world
                                .terrain
                                .crossable_with_cancel(from, to, world.config, &|| false)
                        };
                        assert_eq!(
                            world.unit_step_clear(kind, from, to),
                            expected,
                            "{from:?} to {to:?}"
                        );
                    }
                }
            }
        }
        world
            .unit_step_clear(kind, TileCoord::new(20, 20), TileCoord::new(21, 21))
            .unwrap()
    };
    assert!(check(&world));
    let Terrain::Map { overlay, .. } = &mut world.terrain else {
        unreachable!()
    };
    overlay.add_footprint(area).unwrap();
    world.collision_closed(area);
    assert!(!check(&world));
    let Terrain::Map { overlay, .. } = &mut world.terrain else {
        unreachable!()
    };
    overlay.remove_footprint(area);
    world.collision_opened(area);
    assert!(check(&world));
}
