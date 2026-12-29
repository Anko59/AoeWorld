use super::*;
use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig};

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}
fn world() -> GameWorld {
    GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap()
}

#[test]
fn nearby_interaction_contacts_remain_distinct_but_exact_repeats_keep_progress() {
    let mut w = world();
    let id = w.spawn_unit(PlayerId(0), at(20, 20)).unwrap();
    w.issue_task_move(id, at(100, 20)).unwrap();
    for _ in 0..8 {
        w.advance();
    }
    let before = w.canonical_hash();
    w.issue_task_move(id, at(100, 20)).unwrap();
    assert_eq!(w.canonical_hash(), before);
    w.issue_task_move(id, at(101, 20)).unwrap();
    assert_eq!(w.movement_order(id).unwrap().destination, at(101, 20));
}
