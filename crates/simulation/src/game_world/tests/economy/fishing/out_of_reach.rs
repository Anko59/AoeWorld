//! A fish a ship could not reach within a route search is remembered only
//! when the water regions prove it cut off (#1378, #1524 rule 3), and the
//! memory lasts exactly as long as that proof, with no timeout
//! (`navy::seas` holds a cut-off sea; `aoe_map` regions test the witness).
use super::*;

#[test]
fn a_ship_search_that_ran_out_on_joined_water_is_not_remembered() {
    let mut world = coast();
    let player = PlayerId(0);
    let water = |w: &GameWorld, x: i32, y: i32| {
        w.unit_tile_passable(UnitKind::FishingShip, TileCoord::new(x, y), &|| false)
            .unwrap()
    };
    let crate::Terrain::Map { generator, .. } = world.terrain() else {
        panic!()
    };
    let node = (0..5)
        .flat_map(|cy| (0..8).flat_map(move |cx| generator.chunk(cx, cy).unwrap().resources))
        .find(|n| {
            n.object == ObjectKind::DeepFish
                && n.tile.y > 8
                && (-8..=8).all(|dx| (1..=3).all(|dy| water(&world, n.tile.x + dx, n.tile.y + dy)))
        })
        .expect("a fish beside a straight reach of water");
    let (fx, river) = (node.tile.x, node.tile.y + 2);
    let from = TileCoord::new(fx - 8, river);
    let ship = world
        .spawn_kind(
            player,
            UnitKind::FishingShip,
            WorldPosition::from_tile_center(from).unwrap(),
        )
        .unwrap();
    world.issue_gather(player, ship, node.id).unwrap();
    // A search that ran out of work on open water proves nothing.
    world.note_ship_search_limit(ship, from, TileCoord::new(fx - 7, river));
    assert!(!world.fish_out_of_reach(player, node.id, from));
    assert!(
        world.issue_gather(player, ship, node.id).is_ok(),
        "a far fish on joined water is still tried"
    );
}
