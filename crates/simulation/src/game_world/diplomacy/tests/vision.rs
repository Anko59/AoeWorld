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
