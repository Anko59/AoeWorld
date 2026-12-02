use super::*;
use crate::TileVisibility;

#[test]
fn shared_exploration_reveals_ally_and_spotted_enemy_units_until_the_alliance_breaks() {
    let mut world = world();
    let third = PlayerId(2);
    world
        .insert_building(
            third,
            BuildingKind::TownCenter,
            TileRect::from_xywh(100, 30, 4, 4),
            true,
        )
        .unwrap();
    let scout = world.spawn_militia(SECOND, at(131, 105)).unwrap();
    let enemy = world.spawn_militia(third, at(133, 105)).unwrap();
    let tile = TileCoord::new(133, 105);
    assert_eq!(world.visibility(FIRST, tile), TileVisibility::Unexplored);
    assert!(!world.unit_visible_to(FIRST, scout));
    assert!(!world.unit_visible_to(FIRST, enemy));

    let before = world.player_vision_revision(FIRST);
    world
        .set_diplomatic_stance(FIRST, SECOND, DiplomaticStance::Ally)
        .unwrap();
    assert_ne!(world.player_vision_revision(FIRST), before);
    assert_eq!(world.visibility(FIRST, tile), TileVisibility::Visible);
    assert!(world.unit_visible_to(FIRST, scout));
    assert!(world.unit_visible_to(FIRST, enemy));
    assert_eq!(
        world.visibility(third, TileCoord::new(31, 31)),
        TileVisibility::Unexplored
    );

    world
        .set_diplomatic_stance(SECOND, FIRST, DiplomaticStance::Neutral)
        .unwrap();
    assert_eq!(world.visibility(FIRST, tile), TileVisibility::Explored);
    assert_eq!(
        world.visibility(FIRST, TileCoord::new(31, 31)),
        TileVisibility::Visible
    );
    assert!(!world.unit_visible_to(FIRST, scout));
    assert!(!world.unit_visible_to(FIRST, enemy));
}

#[test]
fn shared_sight_updates_with_allied_units_and_survives_restore_without_crossing_alliances() {
    let mut world = world();
    let third = PlayerId(2);
    world
        .insert_building(
            third,
            BuildingKind::TownCenter,
            TileRect::from_xywh(100, 30, 4, 4),
            true,
        )
        .unwrap();
    world
        .set_diplomatic_stance(FIRST, SECOND, DiplomaticStance::Ally)
        .unwrap();
    world
        .set_diplomatic_stance(SECOND, third, DiplomaticStance::Ally)
        .unwrap();
    let shared = TileCoord::new(131, 105);
    let unshared = TileCoord::new(155, 105);
    let scout = world.spawn_militia(SECOND, at(shared.x, shared.y)).unwrap();
    world
        .spawn_militia(third, at(unshared.x, unshared.y))
        .unwrap();
    assert_eq!(world.visibility(FIRST, shared), TileVisibility::Visible);
    assert_eq!(
        world.visibility(FIRST, unshared),
        TileVisibility::Unexplored
    );
    assert_eq!(world.visibility(SECOND, unshared), TileVisibility::Visible);

    let destination = TileCoord::new(131, 120);
    world
        .issue_move(scout, at(destination.x, destination.y))
        .unwrap();
    for _ in 0..200 {
        world.advance();
        if world.visibility(FIRST, shared) == TileVisibility::Explored {
            break;
        }
    }
    assert_eq!(world.visibility(FIRST, shared), TileVisibility::Explored);
    let scout_tile = world.unit(scout).unwrap().position.tile_floor();
    assert_ne!(scout_tile, shared);
    assert_eq!(world.visibility(FIRST, scout_tile), TileVisibility::Visible);

    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(world.config()).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(
        restored.visibility(FIRST, scout_tile),
        TileVisibility::Visible
    );
    assert_eq!(
        restored.visibility(FIRST, unshared),
        TileVisibility::Unexplored
    );
    restored.issue_delete(SECOND, &[scout]).unwrap();
    assert_eq!(
        restored.visibility(FIRST, scout_tile),
        TileVisibility::Explored
    );
}

#[test]
fn shared_sight_updates_and_hashes_match_at_one_and_four_workers() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut world = world();
                world
                    .set_diplomatic_stance(FIRST, SECOND, DiplomaticStance::Ally)
                    .unwrap();
                for (seat, x) in [(FIRST, 127), (SECOND, 133)] {
                    let unit = world.spawn_militia(seat, at(x, 105)).unwrap();
                    world.issue_move(unit, at(x, 122)).unwrap();
                }
                let before = world.shared_vision_updates();
                for _ in 0..75 {
                    world.advance();
                }
                let shared_moves = world.shared_vision_updates() - before;
                assert!(shared_moves > 0);
                (world.canonical_hash(), shared_moves)
            })
    };
    assert_eq!(run(1), run(4));
}

#[test]
fn only_complete_allied_market_positions_are_shared() {
    let mut world = world();
    for (kind, complete, x) in [
        (BuildingKind::Market, true, 150),
        (BuildingKind::Market, false, 160),
        (BuildingKind::TownCenter, true, 170),
    ] {
        world
            .insert_building(SECOND, kind, TileRect::from_xywh(x, 145, 4, 4), complete)
            .unwrap();
    }
    let tile = TileCoord::new(152, 147);
    assert_eq!(world.allied_market_positions(FIRST).next(), None);
    assert_eq!(
        world.visibility(FIRST, tile),
        crate::TileVisibility::Unexplored
    );
    assert!(
        world
            .known_buildings(FIRST)
            .iter()
            .all(|building| building.player == FIRST)
    );
    world
        .set_diplomatic_stance(FIRST, SECOND, DiplomaticStance::Ally)
        .unwrap();
    assert_eq!(
        world.allied_market_positions(FIRST).collect::<Vec<_>>(),
        [(SECOND, tile)]
    );
    assert_eq!(
        world.visibility(FIRST, tile),
        crate::TileVisibility::Visible
    );
    assert!(
        world
            .known_buildings(FIRST)
            .iter()
            .any(|building| building.player == SECOND && building.kind == BuildingKind::Market)
    );
    world
        .set_diplomatic_stance(FIRST, SECOND, DiplomaticStance::Enemy)
        .unwrap();
    assert_eq!(world.allied_market_positions(FIRST).next(), None);
    assert_eq!(
        world.visibility(FIRST, tile),
        crate::TileVisibility::Explored
    );
}
