use super::*;
use crate::TileVisibility;

#[test]
fn an_ally_does_not_see_what_only_its_ally_sees_and_joining_or_leaving_changes_nothing() {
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
    // The owner sees its own sight; the ally-to-be does not.
    assert_eq!(world.visibility(SECOND, tile), TileVisibility::Visible);
    assert_eq!(world.visibility(FIRST, tile), TileVisibility::Unexplored);
    assert!(!world.unit_visible_to(FIRST, scout));
    assert!(!world.unit_visible_to(FIRST, enemy));

    let before = world.player_vision_revision(FIRST);
    world
        .set_diplomatic_stance(FIRST, SECOND, DiplomaticStance::Ally)
        .unwrap();
    assert_eq!(
        world.diplomatic_stance(FIRST, SECOND),
        DiplomaticStance::Ally
    );
    assert_eq!(world.player_vision_revision(FIRST), before);
    assert_eq!(world.visibility(FIRST, tile), TileVisibility::Unexplored);
    assert!(!world.unit_visible_to(FIRST, scout));
    assert!(!world.unit_visible_to(FIRST, enemy));

    // Moving the ally's scout about still gives FIRST nothing.
    world.issue_move(scout, at(131, 120)).unwrap();
    for _ in 0..200 {
        world.advance();
        if world.unit(scout).unwrap().position.tile_floor() == TileCoord::new(131, 120) {
            break;
        }
    }
    assert_eq!(world.visibility(FIRST, tile), TileVisibility::Unexplored);
    assert!(!world.unit_visible_to(FIRST, scout));

    // Leaving the alliance changes nothing in visibility either.
    let before = world.player_vision_revision(FIRST);
    world
        .set_diplomatic_stance(SECOND, FIRST, DiplomaticStance::Neutral)
        .unwrap();
    assert_eq!(world.player_vision_revision(FIRST), before);
    assert_eq!(world.visibility(FIRST, tile), TileVisibility::Unexplored);
    assert_eq!(
        world.visibility(FIRST, TileCoord::new(31, 31)),
        TileVisibility::Visible
    );
    assert!(!world.unit_visible_to(FIRST, scout));
    assert!(!world.unit_visible_to(FIRST, enemy));

    // Rejoining the alliance still shares no sight.
    world
        .set_diplomatic_stance(FIRST, SECOND, DiplomaticStance::Ally)
        .unwrap();
    assert_eq!(world.visibility(FIRST, tile), TileVisibility::Unexplored);
    assert!(!world.unit_visible_to(FIRST, scout));
    assert!(!world.unit_visible_to(FIRST, enemy));
}

#[test]
fn only_complete_allied_market_positions_are_listed_without_sharing_sight() {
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
    // The market is listed for tribute, but its sight is not shared.
    assert_eq!(
        world.allied_market_positions(FIRST).collect::<Vec<_>>(),
        [(SECOND, tile)]
    );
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
        .set_diplomatic_stance(FIRST, SECOND, DiplomaticStance::Enemy)
        .unwrap();
    assert_eq!(world.allied_market_positions(FIRST).next(), None);
    assert_eq!(
        world.visibility(FIRST, tile),
        crate::TileVisibility::Unexplored
    );
}

#[test]
fn a_conquered_army_passes_current_sight_once_without_donating_exploration() {
    use crate::{Age, Tech, UnitKind};
    for humans in [&[][..], &[FIRST], &[SECOND], &[FIRST, SECOND]] {
        let mut game = world();
        game.set_human_seats(humans);
        let winner = game.economy.players.get_mut(&FIRST).unwrap();
        winner.age = Age::Feudal;
        winner.researched |= Tech::FeudalAge.bit();
        let old = TileCoord::new(73, 158);
        let gone = game.spawn_militia(SECOND, at(old.x, old.y)).unwrap();
        game.kill_unit(game.lookup[&gone]);
        let tile = TileCoord::new(96, 95);
        let own = game.spawn_militia(FIRST, at(tile.x, tile.y)).unwrap();
        let mut soldiers = vec![];
        for _ in 0..300 {
            soldiers.push(game.spawn_militia(SECOND, at(tile.x, tile.y)).unwrap());
        }
        // A Scout gains two tiles in the new realm. Its disc must be
        // recalculated even when the Militia can pass theirs unchanged.
        let scout = game
            .spawn_kind(SECOND, UnitKind::Scout, at(135, 95))
            .unwrap();
        let before = game.unit_observer(&game.unit(scout).unwrap()).unwrap().2;
        let touches = game.vision_storage(FIRST).2;
        game.transfer_conquered_assets(SECOND, FIRST, &mut Vec::new());
        let after = game.unit_observer(&game.unit(scout).unwrap()).unwrap().2;
        assert_eq!(after, before + 2);
        if humans.len() != 1 {
            assert!(
                game.vision_storage(FIRST).2 - touches < 300 * 5,
                "avoid replaying every disc"
            );
        }
        assert_eq!(game.visibility(FIRST, old), TileVisibility::Unexplored);
        assert_eq!(game.visibility(SECOND, old), TileVisibility::Explored);
        assert_eq!(game.visibility(SECOND, tile), TileVisibility::Explored);
        let visible = |game: &GameWorld| {
            (80..112)
                .flat_map(|y| {
                    (80..155).map(move |x| {
                        game.visibility(FIRST, TileCoord::new(x, y)) == TileVisibility::Visible
                    })
                })
                .collect::<Vec<_>>()
        };
        let observed = visible(&game);
        for id in soldiers {
            game.kill_unit(game.lookup[&id]);
        }
        assert_eq!(game.visibility(FIRST, tile), TileVisibility::Visible);
        assert_eq!(visible(&game), observed);
        game.kill_unit(game.lookup[&own]);
        assert_eq!(game.visibility(FIRST, tile), TileVisibility::Explored);
        let remaining = visible(&game);
        game.set_fog_disabled(true);
        game.set_fog_disabled(false);
        assert_eq!(visible(&game), remaining);
    }
}

#[test]
fn a_truce_alone_lists_markets_and_docks_without_sharing_sight() {
    let mut world = world();
    for (kind, x) in [(BuildingKind::Market, 150), (BuildingKind::Dock, 160)] {
        world
            .insert_building(SECOND, kind, TileRect::from_xywh(x, 145, 4, 4), true)
            .unwrap();
    }
    assert_eq!(world.allied_trade_positions(FIRST).count(), 0);
    world.agree_truce(FIRST, SECOND, 2).unwrap();
    assert_eq!(world.allied_trade_positions(FIRST).count(), 2);
    let tile = TileCoord::new(152, 147);
    assert_eq!(world.visibility(FIRST, tile), TileVisibility::Unexplored);
    world.advance();
    world.advance();
    assert_eq!(world.allied_trade_positions(FIRST).count(), 0);
}
