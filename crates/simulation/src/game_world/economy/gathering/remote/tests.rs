use super::*;
use aoe_core::{Seed, TileRect, WorldConfig};

#[test]
fn timed_gathering_pays_the_diagonal_on_the_approach_and_each_haul() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(1)).unwrap()).unwrap();
    let door = TileCoord::new(19, 19);
    let id = world
        .spawn_villager(PlayerId(0), position(door).unwrap())
        .unwrap();
    let worker = world.unit(id).unwrap();
    let approach = world.trip_leg(&worker);
    let haul = world.trip_walk(&worker, TileRect::from_xywh(20, 20, 3, 3));

    assert_eq!(approach(door, door), 0);
    assert_eq!(haul(door), 0);
    let five = world.office_walk_ticks(&worker, 5);
    assert_eq!(approach(door, TileCoord::new(16, 15)), five);
    assert_eq!(haul(TileCoord::new(16, 15)), 2 * five);

    // From one tile beyond each edge, the way to the corner is √2 tiles.
    let one = haul(TileCoord::new(18, 19));
    let diagonal = haul(TileCoord::new(18, 18));
    assert!(one < diagonal && diagonal < haul(TileCoord::new(17, 19)));
    assert_eq!(diagonal, 2 * approach(door, TileCoord::new(18, 18)));
}
