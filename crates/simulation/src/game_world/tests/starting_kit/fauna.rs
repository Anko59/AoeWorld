use super::*;
use aoe_core::AnimalKind;

fn savanna() -> GameWorld {
    let mut world = barren();
    world.terrain = super::super::far_orders::prepared_terrain(vec![0; 4], vec![16; 4]);
    let Terrain::Map { generator, .. } = &mut world.terrain else {
        unreachable!()
    };
    *generator = generator
        .clone()
        .with_region(-20_000_000, 340_000_000, 60_000);
    world
}

#[test]
fn land_near_a_unit_is_filled_from_its_habitat() {
    let mut world = savanna();
    let near = aoe_core::WorldPosition::from_tile_center(TileCoord::new(2048, 2048)).unwrap();
    world.spawn_villager(PlayerId(0), near).unwrap();
    for _ in 0..2 * world.config().tick_hz {
        world.advance();
    }
    let game = world.animals().filter(|a| a.owner.is_none()).count();
    // Nine squares of savanna round the villager, six grazers in most.
    assert!(game >= 30, "{game} animals");
}

#[test]
fn the_same_prepared_savanna_yields_the_same_herds_at_one_and_four_workers() {
    let play = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let at = TileCoord::new(2048, 2048);
                let mut world = savanna();
                world.initialize_village(PlayerId(0), at).unwrap();
                let kinds: Vec<_> = world.animals().map(|a| a.kind).collect();
                assert!(kinds.contains(&AnimalKind::Lion));
                assert!(
                    kinds
                        .iter()
                        .any(|k| matches!(k, AnimalKind::Elephant | AnimalKind::Rhinoceros))
                );
                let mut control = barren();
                control.terrain =
                    super::super::far_orders::prepared_terrain(vec![0; 4], vec![16; 4]);
                control.initialize_village(PlayerId(0), at).unwrap();
                let measure = |w: &GameWorld| {
                    w.animals()
                        .fold([0_u32; 4], |[food, attackers, hp, damage], a| {
                            let attack = u32::from(a.kind.rules().attack);
                            [
                                food + u32::from(a.food_remaining),
                                attackers + u32::from(attack != 0),
                                hp + u32::from(a.hp) * u32::from(attack != 0),
                                damage + attack,
                            ]
                        })
                };
                assert_eq!(measure(&world), measure(&control));
                let saved = world.map_herd_snapshot();
                let mut again = savanna();
                again.initialize_village(PlayerId(0), at).unwrap();
                again.restore_map_herds(saved).unwrap();
                assert_eq!(
                    world.animals().copied().collect::<Vec<_>>(),
                    again.animals().copied().collect::<Vec<_>>()
                );
                for _ in 0..50 {
                    world.advance();
                }
                world.canonical_hash()
            })
    };
    assert_eq!(play(1), play(4));
}
