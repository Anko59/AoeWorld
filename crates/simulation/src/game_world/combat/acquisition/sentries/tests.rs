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
fn every_idle_soldier_gets_a_personal_look_within_four_turns() {
    let (mut w, [a, b, _]) = outpost();
    // The lower id can always volunteer first. Every sliding four-turn
    // window still gives the other soldier a look from its own position.
    let mut personal = Vec::new();
    for tick in 0..12 {
        w.tick.0 = tick;
        let mut ids = vec![a, b];
        let reserves = w.post_sentries(&mut ids, 1);
        assert_eq!(ids[0], a);
        personal.push(ids.contains(&b));
        if ids.len() == 1 {
            assert_eq!(reserves, [(b, a)]);
        } else {
            assert!(reserves.is_empty());
        }
    }
    assert!(
        personal
            .windows(4)
            .all(|turns| turns.iter().filter(|&&own| own).count() == 1)
    );
}

#[test]
fn separate_idle_phases_cannot_keep_each_other_from_looking() {
    let (mut w, [a, b, _]) = outpost();
    // On the 10 Hz clock A used to reclaim the post before B every
    // fourth second, even when only B could see an approaching enemy.
    let mut visits = [0; 2];
    for tick in 0..80 {
        w.tick.0 = tick;
        for (i, id) in [a, b].into_iter().enumerate() {
            if (tick + u64::from(id.0)).is_multiple_of(10) {
                let mut ids = vec![id];
                assert!(w.post_sentries(&mut ids, 10).is_empty());
                assert_eq!(ids, [id]);
                visits[i] += 1;
            }
        }
    }
    assert_eq!(visits, [8, 8]);
}

#[test]
fn an_order_to_the_lookout_leaves_no_post_behind() {
    let (mut w, [a, b, c]) = outpost();
    w.post_sentries(&mut vec![a], 1);
    w.begin_autonomous_attack(a, c, at(97));
    w.tick.0 += 1;
    let mut ids = vec![a, b];
    assert!(w.post_sentries(&mut ids, 1).is_empty());
    assert_eq!(ids, [a, b]);
}

#[test]
fn stand_ground_keeps_the_active_turn_between_idle_looks() {
    let (mut w, [a, _, _]) = outpost();
    w.issue_stance(PlayerId(0), &[a], CombatStance::StandGround)
        .unwrap();
    w.tick.0 = 12 - u64::from(a.0) % 10;
    let mut ids = vec![a];
    assert!(w.post_sentries(&mut ids, 10).is_empty());
    assert_eq!(ids, [a]);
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
