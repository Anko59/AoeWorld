use super::*;

#[test]
fn attack_move_breaches_an_enemy_wall_and_finishes_the_original_order() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let (mut world, _, _) = village();
                world.set_fog_disabled(true);
                let o = TileCoord::new(100, 100);
                let wall = fort(&mut world, o, true)[0];
                world.economy.buildings.get_mut(&wall).unwrap().hp = 32;
                let army = militia(&mut world, 1, &block(103, 111, 20));
                let target = WorldPosition::from_tile_center(TileCoord::new(105, 104)).unwrap();
                let blocked = WorldPosition::from_tile_center(TileCoord::new(105, 108)).unwrap();
                assert!(
                    world
                        .issue_formation_move(
                            PlayerId(1),
                            &army,
                            Formation::Box,
                            blocked,
                            false,
                            true
                        )
                        .is_ok()
                );
                world
                    .issue_formation_move(PlayerId(1), &army, Formation::Box, target, true, true)
                    .unwrap();
                advance(&mut world, 2_400);
                let remaining = world.building(wall).map(|b| b.hp);
                assert_eq!(remaining, None, "the clicked gate survived");
                let entered = army
                    .iter()
                    .filter(|&&id| {
                        let at = world.unit(id).unwrap().position.tile_floor();
                        (101..110).contains(&at.x) && (101..108).contains(&at.y)
                    })
                    .count();
                assert!(
                    entered >= 5,
                    "the army never followed its queued order into the fort: {:#?}",
                    army.iter()
                        .map(|&id| {
                            let u = world.unit(id).unwrap();
                            (
                                u.position.tile_floor(),
                                u.attack_target,
                                world.movement_waypoints(id),
                            )
                        })
                        .collect::<Vec<_>>()
                );
                world.canonical_hash()
            })
    };
    assert_eq!(run(1), run(4));
}

#[test]
fn attack_move_routes_around_own_and_allied_walls() {
    for owner in [PlayerId(0), PlayerId(1)] {
        let (mut world, _, _) = village();
        world.set_fog_disabled(true);
        world
            .initialize_village(PlayerId(1), TileCoord::new(145, 145))
            .unwrap();
        world
            .set_diplomatic_stance(PlayerId(0), PlayerId(1), aoe_core::DiplomaticStance::Ally)
            .unwrap();
        let army = militia(&mut world, 0, &[(100, 102)]);
        let wall = world
            .insert_building(
                owner,
                BuildingKind::PalisadeWall,
                aoe_core::TileRect::from_xywh(106, 102, 1, 1),
                true,
            )
            .unwrap();
        let hp = world.building(wall).unwrap().hp;
        let target = WorldPosition::from_tile_center(TileCoord::new(114, 102)).unwrap();
        world
            .issue_formation_move(PlayerId(0), &army, Formation::Line, target, false, true)
            .unwrap();
        let order = world.movement_order(army[0]).unwrap();
        assert_eq!(order.destination, target, "the {owner:?} wall is no breach");
        for _ in 0..600 {
            world.advance();
            let unit = world.unit(army[0]).unwrap();
            assert_ne!(unit.position.tile_floor(), TileCoord::new(106, 102));
            assert_ne!(unit.attack_target, Some(wall));
        }
        assert_eq!(world.building(wall).unwrap().hp, hp);
    }
}
