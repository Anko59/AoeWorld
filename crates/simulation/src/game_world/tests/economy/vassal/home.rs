//! With the raid at the Castle the soldiers still gather first.
use super::muster::{US, alive, bait, east, keep, line, ours, seconds, theirs};
use super::*;
use aoe_core::CombatStance;

/// Raiders too tough for the Castle's arrows to thin out during a test.
fn toughen(w: &mut GameWorld, ids: &[EntityId], hp: u16) {
    for &id in ids {
        let index = w.lookup[&id];
        w.units[index].state.hp = hp;
        w.units[index].state.max_hp = hp;
    }
}

/// Soldiers lost when recruits arrive one at a time while a strong raid stands
/// under the Castle, with the Vassal in command or each sent in by hand at the
/// nearest enemy as soon as he is idle.
fn trickle_losses(by_hand: bool) -> usize {
    let (mut w, _) = keep();
    let raid = theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::Defensive,
        &line(99, 88, 8),
    );
    toughen(&mut w, &raid, 200);
    let mut soldiers = Vec::new();
    for turn in 0..100 {
        if turn % 10 == 0 && soldiers.len() < 8 {
            soldiers.extend(ours(&mut w, UnitKind::Militia, &[(80, 92)]));
        }
        if by_hand {
            for &id in &soldiers {
                let Some(u) = w.unit(id).filter(|u| u.attack_target.is_none()) else {
                    continue;
                };
                let from = u.position.tile_floor();
                let nearest = raid
                    .iter()
                    .filter_map(|&r| w.unit(r))
                    .filter(|r| r.hp > 0)
                    .min_by_key(|r| {
                        let at = r.position.tile_floor();
                        ((at.x - from.x).abs() + (at.y - from.y).abs(), r.id)
                    })
                    .map(|r| r.id);
                if let Some(target) = nearest {
                    let _ = w.issue_attack(US, id, target);
                }
            }
        }
        seconds(&mut w, 1);
    }
    soldiers.len() - alive(&w, &soldiers)
}

#[test]
fn recruits_do_not_trickle_into_a_strong_raid_at_home() {
    let (old, new) = (trickle_losses(true), trickle_losses(false));
    assert!(new < old, "old {old}, new {new}");
}

#[test]
fn a_scout_at_the_castle_does_not_stop_a_group_falling_back() {
    let (mut w, _) = keep();
    let first = ours(&mut w, UnitKind::Militia, &line(98, 90, 4));
    bait(&mut w);
    for _ in 0..(60 * w.config().tick_hz) {
        w.advance();
        if first.iter().all(|&id| east(&w, id) > 12) {
            break;
        }
    }
    assert!(first.iter().all(|&id| east(&w, id) > 12), "they went out");
    let scout = theirs(
        &mut w,
        UnitKind::Scout,
        CombatStance::NoAttack,
        &[(92, 101)],
    );
    toughen(&mut w, &scout, 60_000);
    theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &line(124, 85, 15),
    );
    seconds(&mut w, 40);
    for &id in &first {
        assert!(
            w.unit(id).is_none() || east(&w, id) <= 11,
            "{}",
            east(&w, id)
        );
    }
}

#[test]
fn a_walled_pocket_is_not_the_gathering_point() {
    let (mut w, _) = keep();
    for (x, y) in (95..=99).flat_map(|x| (90..=94).map(move |y| (x, y))) {
        if x == 95 || x == 99 || y == 90 || y == 94 {
            w.insert_building(
                US,
                BuildingKind::PalisadeWall,
                TileRect::from_xywh(x, y, 1, 1),
                true,
            )
            .unwrap();
        }
    }
    ours(&mut w, UnitKind::Militia, &line(88, 96, 8));
    let raid = theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &[(114, 92)],
    );
    seconds(&mut w, 90);
    assert_eq!(alive(&w, &raid), 0);
}

#[test]
fn with_fog_on_a_weak_group_stays_together_under_the_castle() {
    let (mut w, _) = keep();
    w.set_fog_disabled(false);
    let soldiers = ours(&mut w, UnitKind::Militia, &line(96, 91, 3));
    let raid = theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &line(100, 88, 9),
    );
    toughen(&mut w, &raid, 400);
    for _ in 0..30 {
        seconds(&mut w, 1);
        for &id in &soldiers {
            assert!(east(&w, id) <= 11, "left the Castle: {}", east(&w, id));
        }
    }
    assert_eq!(alive(&w, &soldiers), 3);
}

/// Four Militia against whatever stands east of the Castle: they stay.
fn they_stay(w: &mut GameWorld, raiders: &[EntityId]) {
    toughen(w, raiders, 60_000);
    let soldiers = ours(w, UnitKind::Militia, &line(96, 89, 4));
    for _ in 0..30 {
        seconds(w, 1);
        for &id in &soldiers {
            assert!(east(w, id) <= 11, "left the Castle: {}", east(w, id));
        }
    }
}

#[test]
fn a_lone_enemy_in_front_does_not_hide_the_army_behind_him() {
    let (mut w, _) = keep();
    let scout = theirs(
        &mut w,
        UnitKind::Scout,
        CombatStance::NoAttack,
        &[(108, 90)],
    );
    theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &line(132, 85, 12),
    );
    they_stay(&mut w, &scout);
}

#[test]
fn a_few_soldiers_are_not_sent_at_an_enemy_captain() {
    let (mut w, _) = keep();
    let captain = theirs(
        &mut w,
        UnitKind::Captain,
        CombatStance::NoAttack,
        &[(108, 90)],
    );
    they_stay(&mut w, &captain);
}

#[test]
fn a_group_falling_back_at_home_is_not_sent_in_again() {
    let (mut w, _) = keep();
    // Opposite the raid, where they gather when it stands on the usual point.
    let soldiers = ours(&mut w, UnitKind::Militia, &line(87, 90, 4));
    let first = theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &line(101, 91, 2),
    );
    toughen(&mut w, &first, 100);
    seconds(&mut w, 6);
    for &id in &soldiers {
        assert!(east(&w, id) > -5, "they went out: {}", east(&w, id));
    }
    let more = theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &line(100, 89, 6),
    );
    toughen(&mut w, &more, 400);
    seconds(&mut w, 3);
    for _ in 0..(10 * w.config().tick_hz) {
        w.advance();
        for &id in &soldiers {
            assert!(
                w.offensive_continuation(id).is_none(),
                "sent back by attack-move"
            );
        }
    }
    for &id in &soldiers {
        assert!(east(&w, id) <= 0, "did not fall back: {}", east(&w, id));
    }
}
