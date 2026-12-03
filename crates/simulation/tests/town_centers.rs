use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig};
use aoe_simulation::{BuildingKind, GameWorld};

#[test]
fn a_seats_town_center_lookup_excludes_other_seats() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let seat = PlayerId(0);
    let first = world
        .place_town_center(seat, TileCoord::new(32, 32))
        .unwrap();
    world
        .place_town_center(PlayerId(1), TileCoord::new(82, 82))
        .unwrap();
    let expansion = world
        .place_town_center(seat, TileCoord::new(108, 108))
        .unwrap();

    let towns = world
        .player_buildings_of(seat, BuildingKind::TownCenter)
        .map(|building| building.id)
        .collect::<Vec<_>>();
    assert_eq!(towns, [first, expansion]);
}
