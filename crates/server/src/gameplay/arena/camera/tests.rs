use super::*;
use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig};

#[test]
fn the_busiest_jobs_come_first_and_the_caption_area_does_not_count() {
    let sites = busiest(
        [1, 24, 26, 12, 14, 16, 28]
            .map(|x| TileCoord::new(x, 12))
            .into_iter(),
    );
    // The recorder chooses how many to try. The two single-worker sites
    // follow in tile order, independent of gatherer order.
    assert_eq!(
        sites,
        [[26.5, 12.5], [13.5, 12.5], [1.5, 12.5], [16.5, 12.5]]
    );
    let camera = Camera {
        x: 26.5,
        y: 12.5,
        across: 16.0,
        down: 18.0,
        work_for: Some(0),
    };
    let low = WorldPosition::from_tile_center(TileCoord::new(32, 18)).unwrap();
    assert!(camera.contains(low));
    assert!(!camera.inside(low, 0.5));
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    let centre = WorldPosition::from_tile_center(TileCoord::new(26, 12)).unwrap();
    world.spawn_villager(PlayerId(0), centre).unwrap();
    let frame = camera.after(&world, camera.before(&world));
    assert_eq!(frame.men, 1);
    assert!(frame.workers.is_empty(), "idle villagers are not at work");
    assert!(frame.sites.is_empty());
}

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
        work_for: None,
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
