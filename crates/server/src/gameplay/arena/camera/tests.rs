use super::*;
use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig};

#[test]
fn the_camera_measures_the_actual_killing_blow_inside_the_diamond() {
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let a = world.spawn_militia(PlayerId(0), at(50, 50)).unwrap();
    let b = world.spawn_militia(PlayerId(1), at(51, 50)).unwrap();
    world.spawn_militia(PlayerId(2), at(53, 53)).unwrap();
    world.issue_attack(PlayerId(0), a, b).unwrap();
    let camera = Camera {
        x: 50.5,
        y: 50.5,
        across: 4.0,
        down: 4.0,
    };
    assert_eq!(camera.before(&world).len(), 2);
    for _ in 0..2000 {
        let before = camera.before(&world);
        world.advance();
        let frame = camera.after(&world, before);
        assert_eq!(frame.held, 0);
        assert_eq!(frame.full, frame.men);
        if !frame.melee.is_empty() {
            assert!(frame.melee[0] <= 1.5);
            return;
        }
    }
    panic!("no melee death measured");
}
