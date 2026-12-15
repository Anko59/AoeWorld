use super::*;
use aoe_core::TileRect;

/// The cap kept by `housing_changed` against a full recount of the buildings.
fn drift(world: &mut GameWorld, player: PlayerId) -> (u32, u32) {
    let kept = world.player_economy(player).unwrap().population_cap;
    world.refresh_population_cap(player);
    (kept, world.player_economy(player).unwrap().population_cap)
}

fn assert_exact(world: &mut GameWorld, step: &str) {
    for player in [PlayerId(0), PlayerId(1)] {
        let (kept, counted) = drift(world, player);
        assert_eq!(kept, counted, "{step}: player {player:?} cap drifted");
    }
}

/// Houses and Town Centers built, finished, destroyed, converted and handed
/// over leave the incrementally kept cap equal to a full recount.
#[test]
fn the_incremental_population_cap_matches_a_full_recount() {
    let (mut world, _, _) = village();
    world
        .initialize_village(PlayerId(1), TileCoord::new(150, 150))
        .unwrap();
    assert_exact(&mut world, "villages");
    let house = |world: &mut GameWorld, owner: PlayerId, x: i32, done: bool| {
        world
            .insert_building(
                owner,
                BuildingKind::House,
                TileRect::from_xywh(x, 100, 2, 2),
                done,
            )
            .unwrap()
    };
    let before = world.player_economy(PlayerId(0)).unwrap().population_cap;
    let rising = house(&mut world, PlayerId(0), 100, false);
    assert_eq!(
        world.player_economy(PlayerId(0)).unwrap().population_cap,
        before,
        "a foundation houses nobody"
    );
    assert_exact(&mut world, "foundation");
    let builders: Vec<_> = (0..3)
        .map(|i| {
            let tile = TileCoord::new(100 + i, 103);
            world
                .spawn_villager(PlayerId(0), WorldPosition::from_tile_center(tile).unwrap())
                .unwrap()
        })
        .collect();
    world
        .issue_construct(PlayerId(0), &builders, rising)
        .unwrap();
    advance(&mut world, 1500);
    assert!(world.building(rising).unwrap().is_complete());
    assert_eq!(
        world.player_economy(PlayerId(0)).unwrap().population_cap,
        before + 5,
        "a finished house adds its five"
    );
    assert_exact(&mut world, "finished");
    let done: Vec<_> = (0..4)
        .map(|i| house(&mut world, PlayerId(0), 110 + 3 * i, true))
        .collect();
    assert_exact(&mut world, "inserted complete");
    let lost = house(&mut world, PlayerId(0), 130, false);
    world.destroy_building(lost);
    assert_exact(&mut world, "destroyed foundation");
    world.destroy_building(done[0]);
    assert_exact(&mut world, "destroyed house");
    assert!(world.convert_building(done[1], PlayerId(1)));
    assert_exact(&mut world, "converted house");
    let center = world
        .player_buildings_of(PlayerId(0), BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    assert!(world.convert_building(center, PlayerId(1)));
    assert_exact(&mut world, "converted Town Center");
}
