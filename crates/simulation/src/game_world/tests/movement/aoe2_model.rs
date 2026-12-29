//! Integrated traffic regressions: every actor must progress, not just the leader.
use super::*;
use crate::UnitKind;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn distance(a: WorldPosition, b: WorldPosition) -> i64 {
    let x = i64::from(a.x) - i64::from(b.x);
    let y = i64::from(a.y) - i64::from(b.y);
    x * x + y * y
}

#[test]
fn a_large_nearby_population_cannot_hide_the_actual_blocker() {
    let mut w = world();
    w.set_fog_disabled(true);
    let actor = w.spawn_villager(PlayerId(0), at(33, 33)).unwrap();
    for _ in 0..128 {
        w.spawn_villager(PlayerId(0), at(38, 38)).unwrap();
    }
    w.spawn_villager(
        PlayerId(0),
        WorldPosition::new(at(33, 33).x + 200, at(33, 33).y),
    )
    .unwrap();
    assert!(w.local_position_occupied(w.lookup[&actor], w.unit(actor).unwrap().position));
}

#[path = "aoe2_model/obstruction.rs"]
mod obstruction;
