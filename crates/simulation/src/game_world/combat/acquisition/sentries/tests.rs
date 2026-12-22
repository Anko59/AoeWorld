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
fn one_sentry_calls_an_idle_neighbour_to_its_target() {
    let (mut w, [a, b, c]) = outpost();
    let mut ids = vec![a, b, c];
    let reserves = w.post_sentries(&mut ids, 1);
    assert_eq!(ids, [a, c]);
    assert_eq!(reserves, [(b, a)]);
    w.begin_autonomous_attack(a, c, at(97));
    let mut changed = Vec::new();
    w.rally_sentries(reserves, &mut changed);
    assert_eq!(w.unit(b).unwrap().attack_target, Some(c));
    assert_eq!(changed, [b]);
}

#[test]
fn the_human_seat_keeps_both_turns() {
    let (mut w, [a, b, c]) = outpost();
    w.set_human_seats(&[PlayerId(0)]);
    let mut ids = vec![a, b, c];
    let reserves = w.post_sentries(&mut ids, 1);
    assert!(reserves.is_empty());
    assert_eq!(ids, [a, b, c]);
}

#[test]
fn a_distant_duel_charges_the_walk_before_the_first_blow() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    w.set_human_seats(&[PlayerId(5)]);
    let a = w.spawn_militia(PlayerId(0), at(100)).unwrap();
    let b = w.spawn_militia(PlayerId(1), at(110)).unwrap();
    w.issue_attack(PlayerId(0), a, b).unwrap();
    w.issue_attack(PlayerId(1), b, a).unwrap();
    let hp = w.unit(b).unwrap().hp;
    for _ in 0..10 {
        w.advance();
    }
    assert!(w.held_battle_totals().0 > 0);
    assert_eq!(w.unit(b).unwrap().hp, hp);
    for _ in 0..600 {
        w.advance();
        if w.unit(b).is_none_or(|u| u.hp < hp) {
            return;
        }
    }
    panic!("a clear approach should eventually reach combat");
}

#[test]
fn a_new_outpost_report_is_due_four_seconds_after_the_previous_one() {
    let (mut w, [a, b, _]) = outpost();
    let mut ids = vec![a];
    assert!(w.post_sentries(&mut ids, 1).is_empty());
    assert_eq!(ids, [a]);
    w.tick.0 += 3;
    ids = vec![b];
    assert_eq!(w.post_sentries(&mut ids, 1), [(b, a)]);
    assert!(ids.is_empty());
    w.tick.0 += 1;
    ids = vec![b];
    assert!(w.post_sentries(&mut ids, 1).is_empty());
    assert_eq!(ids, [b]);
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
