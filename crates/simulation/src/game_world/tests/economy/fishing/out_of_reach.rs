//! A fish a ship could not reach within a route search is near by air and
//! far by sea: its player's ships stop choosing it for a while (#1378).
use super::*;

#[test]
fn a_fish_beyond_a_ships_search_is_refused_from_that_area_for_a_while() {
    let mut world = coast();
    let player = PlayerId(0);
    world
        .place_town_center(player, TileCoord::new(10, 10))
        .unwrap();
    let origin = site(&world);
    build_dock(&mut world, origin);
    let crate::Terrain::Map { generator, .. } = world.terrain() else {
        panic!()
    };
    let node = (0..5)
        .flat_map(|cy| (0..8).flat_map(move |cx| generator.chunk(cx, cy).unwrap().resources))
        .find(|n| n.object == ObjectKind::DeepFish && n.tile.y > 8)
        .unwrap();
    let at = TileCoord::new(node.tile.x, node.tile.y - 6);
    let ship = world
        .spawn_kind(
            player,
            UnitKind::FishingShip,
            WorldPosition::from_tile_center(at).unwrap(),
        )
        .unwrap();
    world.issue_gather(player, ship, node.id).unwrap();
    // A route that waited too long in the queue ends with the same error as
    // a search at its limit: it says nothing about the fish.
    let index = world.lookup[&ship];
    world.units[index].order = None;
    world.units[index].state.moving = false;
    world.units[index].state.planning = false;
    world.set_movement_error(index, Some(crate::GameWorldError::PathBudgetExceeded));
    world.advance();
    assert!(!world.fish_out_of_reach(player, node.id, at));
    // A search from far across the water reaches its limit: ships starting
    // there stop asking, a ship starting elsewhere (this one) still may.
    world.issue_gather(player, ship, node.id).unwrap();
    let far = TileCoord::new(at.x + 64, at.y);
    world.note_ship_search_limit(ship, far);
    assert!(world.fish_out_of_reach(player, node.id, far));
    assert!(!world.fish_out_of_reach(player, node.id, at));
    assert!(
        world.issue_gather(player, ship, node.id).is_ok(),
        "the ship beside it still fishes"
    );
    world.note_ship_search_limit(ship, at);
    assert_eq!(
        world.issue_gather(player, ship, node.id),
        Err(EconomyError::Movement(crate::GameWorldError::Unreachable)),
        "ships from the area that failed do not ask again"
    );
    let seconds = 121 * world.config().tick_hz;
    advance(&mut world, seconds);
    assert!(!world.fish_out_of_reach(player, node.id, at));
    assert!(
        world.issue_gather(player, ship, node.id).is_ok(),
        "tried again later"
    );
}
