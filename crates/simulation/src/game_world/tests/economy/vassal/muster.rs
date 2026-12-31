//! A Castle's soldiers gather under its arrows and go out together. They used
//! to leave one by one for the enemy nearest the Castle and die on the way.
use super::super::bridges::river_fixture::river_width;
use super::*;
use aoe_core::CombatStance;

pub(super) const US: PlayerId = PlayerId(0);
pub(super) const THEM: PlayerId = PlayerId(1);

pub(super) fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

/// A Castle at (90, 90) with no one of ours on the map but its Vassal.
pub(super) fn keep() -> (GameWorld, EntityId) {
    let (mut w, v, _) = setup();
    w.set_fog_disabled(true);
    let units: Vec<_> = w
        .units
        .iter()
        .filter(|u| u.state.player == US)
        .map(|u| u.state.id)
        .collect();
    for id in units {
        let index = w.lookup[&id];
        w.kill_unit(index);
    }
    w.insert_building(
        THEM,
        BuildingKind::House,
        TileRect::from_xywh(195, 190, 2, 2),
        true,
    )
    .unwrap();
    (w, v)
}

pub(super) fn ours(w: &mut GameWorld, kind: UnitKind, spots: &[(i32, i32)]) -> Vec<EntityId> {
    spots
        .iter()
        .map(|&(x, y)| w.spawn_kind(US, kind, at(x, y)).unwrap())
        .collect()
}

pub(super) fn theirs(
    w: &mut GameWorld,
    kind: UnitKind,
    stance: CombatStance,
    spots: &[(i32, i32)],
) -> Vec<EntityId> {
    let ids: Vec<_> = spots
        .iter()
        .map(|&(x, y)| w.spawn_kind(THEM, kind, at(x, y)).unwrap())
        .collect();
    w.issue_stance(THEM, &ids, stance).unwrap();
    ids
}

pub(super) fn line(x: i32, from: i32, count: i32) -> Vec<(i32, i32)> {
    (0..count).map(|i| (x, from + i)).collect()
}

pub(super) fn alive(w: &GameWorld, ids: &[EntityId]) -> usize {
    ids.iter()
        .filter(|&&id| w.unit(id).is_some_and(|u| u.hp > 0))
        .count()
}

/// Tiles east of the Castle's centre.
pub(super) fn east(w: &GameWorld, id: EntityId) -> i32 {
    w.unit(id).map_or(0, |u| u.position.tile_floor().x - 92)
}

pub(super) fn seconds(w: &mut GameWorld, n: u32) {
    let ticks = n * w.config().tick_hz;
    advance(w, ticks);
}

#[test]
fn scattered_soldiers_gather_before_they_go_out() {
    let (mut w, _) = keep();
    let spots = [(75, 92), (92, 70), (92, 112), (98, 92), (80, 80), (84, 108)];
    let soldiers = ours(&mut w, UnitKind::Militia, &spots);
    theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &line(114, 90, 4),
    );
    for _ in 0..(120 * w.config().tick_hz) {
        w.advance();
        if soldiers.iter().any(|&id| east(&w, id) > 14) {
            break;
        }
    }
    let out = soldiers.iter().filter(|&&id| east(&w, id) > 6).count();
    assert!(out >= 4, "they left together, not one by one: {out}");
}

#[test]
fn an_outnumbered_group_holds_under_the_castle() {
    let (mut w, v) = keep();
    let soldiers = ours(&mut w, UnitKind::Militia, &line(98, 91, 3));
    theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &line(114, 88, 9),
    );
    seconds(&mut w, 60);
    assert!(w.vassal_status(v).unwrap().alert);
    assert_eq!(alive(&w, &soldiers), 3);
    for &id in &soldiers {
        assert_eq!(w.vassal_controller(id), Some(v));
        assert!(east(&w, id) <= 11, "left the Castle: {}", east(&w, id));
    }
}

#[test]
fn a_strong_enough_group_goes_and_wins_with_few_losses() {
    let (mut w, _) = keep();
    let soldiers = ours(&mut w, UnitKind::Militia, &line(98, 88, 10));
    let raid = theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::StandGround,
        &line(114, 90, 4),
    );
    seconds(&mut w, 120);
    assert_eq!(alive(&w, &raid), 0);
    assert!(alive(&w, &soldiers) >= 8, "{}", alive(&w, &soldiers));
}

#[test]
fn the_front_line_is_fought_before_the_archers_behind_it() {
    let (mut w, _) = keep();
    let soldiers = ours(&mut w, UnitKind::Militia, &line(98, 88, 12));
    let front = theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::StandGround,
        &line(112, 89, 6),
    );
    theirs(
        &mut w,
        UnitKind::Archer,
        CombatStance::StandGround,
        &line(118, 90, 3),
    );
    let mut first = None;
    for _ in 0..(120 * w.config().tick_hz) {
        w.advance();
        first = soldiers
            .iter()
            .find_map(|&id| w.unit(id).and_then(|u| u.attack_target));
        if first.is_some() {
            break;
        }
    }
    assert!(
        first.is_some_and(|target| front.contains(&target)),
        "{first:?}"
    );
}

#[test]
fn a_soldier_trained_during_a_raid_joins_the_gathering_point() {
    let (mut w, v) = keep();
    theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &line(114, 88, 9),
    );
    seconds(&mut w, 5);
    let late = ours(&mut w, UnitKind::Militia, &[(80, 92)])[0];
    seconds(&mut w, 40);
    assert_eq!(w.vassal_controller(late), Some(v));
    assert!((2..=11).contains(&east(&w, late)), "{}", east(&w, late));
}

#[test]
fn a_lone_scout_is_chased_off() {
    let (mut w, _) = keep();
    ours(&mut w, UnitKind::Militia, &line(98, 90, 4));
    let scout = theirs(
        &mut w,
        UnitKind::Scout,
        CombatStance::NoAttack,
        &[(114, 92)],
    );
    seconds(&mut w, 60);
    assert_eq!(alive(&w, &scout), 0);
}

#[test]
fn a_group_falls_back_together_when_the_raid_grows() {
    let (mut w, _) = keep();
    let soldiers = ours(&mut w, UnitKind::Militia, &line(98, 90, 6));
    theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &[(122, 92)],
    );
    for _ in 0..(60 * w.config().tick_hz) {
        w.advance();
        if soldiers.iter().all(|&id| east(&w, id) > 12) {
            break;
        }
    }
    assert!(
        soldiers.iter().all(|&id| east(&w, id) > 12),
        "they went out"
    );
    theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &line(124, 85, 15),
    );
    seconds(&mut w, 30);
    for &id in &soldiers {
        assert!(
            w.unit(id).is_none() || east(&w, id) <= 11,
            "{}",
            east(&w, id)
        );
    }
}

/// Enemy villagers who stay alive, so the raid lasts while the group is out.
pub(super) fn bait(w: &mut GameWorld) {
    let id = w.spawn_villager(THEM, at(116, 92)).unwrap();
    let index = w.lookup[&id];
    w.units[index].state.hp = 60_000;
    w.units[index].state.max_hp = 60_000;
}

#[test]
fn late_arrivals_wait_for_the_group_out_and_then_leave_together() {
    let (mut w, _) = keep();
    let first = ours(&mut w, UnitKind::Militia, &line(98, 90, 6));
    bait(&mut w);
    for _ in 0..(60 * w.config().tick_hz) {
        w.advance();
        if first.iter().all(|&id| east(&w, id) > 12) {
            break;
        }
    }
    assert!(first.iter().all(|&id| east(&w, id) > 12), "they went out");
    let late = ours(&mut w, UnitKind::Militia, &line(80, 90, 4));
    seconds(&mut w, 30);
    for &id in &late {
        assert!(east(&w, id) <= 11, "left alone: {}", east(&w, id));
    }
    for id in first {
        if let Some(&index) = w.lookup.get(&id) {
            w.kill_unit(index);
        }
    }
    for _ in 0..(60 * w.config().tick_hz) {
        w.advance();
        if late.iter().any(|&id| east(&w, id) > 14) {
            break;
        }
    }
    let out = late.iter().filter(|&&id| east(&w, id) > 8).count();
    assert!(out >= 3, "they left together: {out}");
}

/// Soldiers lost to militia with archers behind them, from scattered starts,
/// with the Vassal in command or with the single-target order it used to give,
/// repeated by hand: the enemy nearest the Castle, for each soldier alone.
fn losses(by_hand: bool) -> usize {
    let (mut w, _) = keep();
    let spots: Vec<_> = (0..20).map(|i| (98 - 3 * i, 90 + 2 * (i % 3))).collect();
    let soldiers = ours(&mut w, UnitKind::Militia, &spots);
    let mut raid = theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::Defensive,
        &line(114, 88, 8),
    );
    raid.extend(theirs(
        &mut w,
        UnitKind::Archer,
        CombatStance::Defensive,
        &line(118, 88, 8),
    ));
    for _ in 0..240 {
        if by_hand {
            let target = raid
                .iter()
                .filter_map(|&id| w.unit(id).filter(|u| u.hp > 0))
                .min_by_key(|u| {
                    let t = u.position.tile_floor();
                    ((t.x - 92).pow(2) + (t.y - 92).pow(2), u.id)
                })
                .map(|u| u.id);
            if let Some(target) = target {
                for &id in &soldiers {
                    // The fallen take no orders.
                    let _ = w.issue_attack(US, id, target);
                }
            }
        }
        seconds(&mut w, 1);
    }
    assert_eq!(alive(&w, &raid), 0, "by hand: {by_hand}");
    soldiers.len() - alive(&w, &soldiers)
}

#[test]
fn gathering_loses_fewer_soldiers_than_the_old_single_target_order() {
    let (old, new) = (losses(true), losses(false));
    assert!(new < old, "old {old}, new {new}");
}

#[test]
fn a_group_fallen_back_is_not_turned_round_by_reinforcements_waiting() {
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
    ours(&mut w, UnitKind::Militia, &line(98, 86, 12));
    seconds(&mut w, 5);
    theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &line(120, 88, 8),
    );
    let mut nearest: Vec<_> = first.iter().map(|&id| east(&w, id)).collect();
    for _ in 0..30 {
        seconds(&mut w, 1);
        for (low, &id) in nearest.iter_mut().zip(&first) {
            if w.unit(id).is_some() {
                *low = (*low).min(east(&w, id));
            }
        }
    }
    assert!(nearest.iter().all(|&e| e <= 11), "{nearest:?}");
}

#[test]
fn a_captain_is_called_only_to_a_raid_the_joint_strength_can_meet() {
    let (mut w, v) = keep();
    ours(&mut w, UnitKind::Captain, &[(104, 80)]);
    theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &line(114, 80, 20),
    );
    seconds(&mut w, 10);
    assert_eq!(w.vassal_status(v).unwrap().responding, 0);
}

#[test]
fn a_called_captain_is_released_when_the_raid_grows() {
    let (mut w, v) = keep();
    ours(&mut w, UnitKind::Captain, &[(104, 92)]);
    bait(&mut w);
    seconds(&mut w, 10);
    assert_eq!(w.vassal_status(v).unwrap().responding, 1);
    theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &line(118, 82, 20),
    );
    seconds(&mut w, 5);
    assert_eq!(w.vassal_status(v).unwrap().responding, 0);
}

/// An enemy beyond the river, nearer the Castle than the one on our ground:
/// archers in reach shoot him, and the others go for the one they can walk to.
#[test]
fn an_enemy_across_water_is_shot_and_holds_no_group_back() {
    let mut w = river_width(true, 20..23);
    w.set_fog_disabled(true);
    let castle = w
        .insert_building(
            US,
            BuildingKind::Castle,
            TileRect::from_xywh(10, 14, 4, 4),
            true,
        )
        .unwrap();
    let v = w.spawn_kind(US, UnitKind::Vassal, at(9, 16)).unwrap();
    w.issue_garrison(US, v, castle).unwrap();
    w.prepare_navigation(&|| false).unwrap();
    advance(&mut w, 2);
    let archer = ours(&mut w, UnitKind::Archer, &[(19, 16)])[0];
    seconds(&mut w, 3);
    assert_eq!(w.vassal_controller(archer), Some(v));
    let across = theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &[(23, 16)],
    )[0];
    let seen = w.unit(across).unwrap();
    w.economy.stewards.automatic = true;
    w.vassal_defend(v, &[seen], &[], &mut Vec::new());
    w.economy.stewards.automatic = false;
    assert_eq!(w.unit(archer).unwrap().attack_target, Some(across));
    seconds(&mut w, 3);
    assert!(w.unit(across).is_none_or(|u| u.hp < u.max_hp));

    let ashore = theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &[(12, 34)],
    )[0];
    ours(&mut w, UnitKind::Militia, &[(11, 21), (12, 21), (13, 21)]);
    seconds(&mut w, 60);
    assert_eq!(alive(&w, &[ashore]), 0);
}

/// A hit on the Castle from outside its cover once sent every soldier out
/// against any army, each later one alone.
#[test]
fn a_far_hit_on_the_castle_does_not_send_a_weak_group_out() {
    let (mut w, _) = keep();
    let castle = w
        .buildings()
        .find(|b| b.kind == BuildingKind::Castle)
        .unwrap()
        .id;
    let soldiers = ours(&mut w, UnitKind::Militia, &line(98, 91, 3));
    let raid = theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &line(114, 88, 9),
    );
    for _ in 0..30 {
        w.resolve_hit(
            (raid[0], THEM),
            castle,
            1,
            0,
            crate::DamageKind::Melee,
            &mut Vec::new(),
        );
        seconds(&mut w, 1);
    }
    for &id in &soldiers {
        assert!(east(&w, id) <= 11, "left the Castle: {}", east(&w, id));
    }
}

#[test]
fn a_captain_with_no_soldiers_to_wait_for_goes_to_the_raid() {
    let (mut w, v) = keep();
    let captain = ours(&mut w, UnitKind::Captain, &[(98, 92)])[0];
    bait(&mut w);
    seconds(&mut w, 30);
    assert_eq!(w.vassal_status(v).unwrap().responding, 1);
    assert!(east(&w, captain) > 14, "{}", east(&w, captain));
}
