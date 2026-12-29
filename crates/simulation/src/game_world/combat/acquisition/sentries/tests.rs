use super::*;
use aoe_core::{Seed, TileCoord, WorldConfig};

fn at(x: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap()
}

fn outpost() -> (GameWorld, [EntityId; 3]) {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    w.set_human_seats(&[PlayerId(5)]);
    let a = w.spawn_militia(PlayerId(0), at(97)).unwrap();
    let b = w.spawn_militia(PlayerId(0), at(98)).unwrap();
    let c = w.spawn_militia(PlayerId(1), at(100)).unwrap();
    w.issue_stance(PlayerId(0), &[a, b], CombatStance::Aggressive)
        .unwrap();
    (w, [a, b, c])
}

#[test]
fn an_outpost_replaces_a_fallen_lookout_on_the_next_turn() {
    let (mut w, [a, b, _]) = outpost();
    w.post_sentries(&mut vec![a], 1);
    let at = w.lookup[&a];
    w.units[at].state.hp = 0;
    w.tick.0 += 1;
    let mut ids = vec![b];
    assert!(w.post_sentries(&mut ids, 1).is_empty());
    assert_eq!(ids, [b]);
}
