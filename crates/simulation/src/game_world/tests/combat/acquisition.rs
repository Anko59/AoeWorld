//! Unordered armies defend their owners without a controller issuing targets.
use super::*;
use crate::{BuildingKind, UnitKind};
mod house_row;
mod passing;
mod roam;
#[test]
fn no_attack_suppresses_acquisition_and_retaliation_but_explicit_orders_work() {
    use aoe_core::CombatStance;
    let (mut w, a, b) = duel();
    w.issue_stance(PlayerId(0), &[a], CombatStance::NoAttack)
        .unwrap();
    advance(&mut w, 10);
    assert_eq!(w.unit(a).unwrap().attack_target, None);
    w.issue_attack(PlayerId(1), b, a).unwrap();
    w.advance();
    assert_eq!(w.unit(a).unwrap().attack_target, None);
    w.issue_attack(PlayerId(0), a, b).unwrap();
    w.advance();
    assert!(w.unit(b).unwrap().last_hit.is_some());
}

#[test]
fn stand_ground_only_acquires_inside_weapon_range_and_never_chases() {
    use aoe_core::CombatStance;
    let mut w = world();
    let a = w
        .spawn_kind(PlayerId(0), UnitKind::Archer, at(100, 100))
        .unwrap();
    let b = w
        .spawn_kind(PlayerId(1), UnitKind::Scout, at(105, 100))
        .unwrap();
    w.issue_stance(PlayerId(0), &[a], CombatStance::StandGround)
        .unwrap();
    w.issue_stance(PlayerId(1), &[b], CombatStance::NoAttack)
        .unwrap();
    advance(&mut w, 10);
    assert_eq!(w.unit(a).unwrap().attack_target, None);
    w.issue_move(b, at(103, 100)).unwrap();
    ticks_until(&mut w, 100, |w| w.unit(a).unwrap().attack_target == Some(b));
    w.issue_move(b, at(110, 100)).unwrap();
    advance(&mut w, 100);
    assert_eq!(w.unit(a).unwrap().position, at(100, 100));
    assert_eq!(w.unit(a).unwrap().attack_target, None);
}

#[test]
fn defensive_pursuit_returns_to_its_origin_and_stance_groups_are_atomic() {
    use aoe_core::CombatStance;
    let mut w = world();
    let a = w.spawn_militia(PlayerId(0), at(100, 100)).unwrap();
    let b = w.spawn_unit(PlayerId(1), at(103, 100)).unwrap();
    assert!(
        w.issue_stance(PlayerId(0), &[a, b], CombatStance::NoAttack)
            .is_err()
    );
    assert_eq!(w.unit(a).unwrap().stance, CombatStance::Aggressive);
    w.issue_stance(PlayerId(0), &[a], CombatStance::Defensive)
        .unwrap();
    w.issue_stance(PlayerId(1), &[b], CombatStance::NoAttack)
        .unwrap();
    advance(&mut w, 20);
    assert_eq!(w.unit(a).unwrap().attack_target, Some(b));
    w.issue_move(b, at(115, 100)).unwrap();
    advance(&mut w, 400);
    assert_eq!(w.unit(a).unwrap().position, at(100, 100));
    assert_eq!(w.unit(a).unwrap().attack_target, None);
}

#[test]
fn dense_crowds_have_bounded_target_work_and_cannot_hide_an_enemy_forever() {
    use aoe_core::CombatStance;
    let mut w = world();
    for _ in 0..300 {
        let id = w.spawn_militia(PlayerId(0), at(100, 100)).unwrap();
        w.issue_stance(PlayerId(0), &[id], CombatStance::NoAttack)
            .unwrap();
    }
    let a = w.spawn_militia(PlayerId(0), at(101, 100)).unwrap();
    let enemy = w.spawn_villager(PlayerId(1), at(102, 100)).unwrap();
    for _ in 0..50 {
        w.advance();
        let stats = w.combat_stats();
        assert!(stats.attack_searches <= 16);
        if w.unit(a).unwrap().attack_target == Some(enemy) {
            return;
        }
    }
    panic!("rotation never inspected the enemy");
}

#[test]
fn an_ai_owned_idle_army_defends_without_python_orders() {
    let mut w = world();
    let ai = w.spawn_militia(PlayerId(37), at(100, 100)).unwrap();
    let enemy = w.spawn_militia(PlayerId(0), at(101, 100)).unwrap();
    advance(&mut w, 20);
    assert_eq!(w.unit(ai).unwrap().attack_target, Some(enemy));
    assert!(w.unit(enemy).unwrap().hp < w.unit(enemy).unwrap().max_hp);
    assert!(w.unit(ai).unwrap().hp < w.unit(ai).unwrap().max_hp);
}

#[test]
fn nearby_idle_soldiers_help_an_ally_under_fire_but_respect_stances_and_move_orders() {
    use aoe_core::CombatStance;
    let mut w = world();
    let victim = w.spawn_militia(PlayerId(0), at(103, 100)).unwrap();
    let source = w
        .spawn_kind(PlayerId(1), UnitKind::Archer, at(107, 100))
        .unwrap();
    let helper = w.spawn_militia(PlayerId(0), at(100, 100)).unwrap();
    let hold = w.spawn_militia(PlayerId(0), at(100, 101)).unwrap();
    let passive = w.spawn_militia(PlayerId(0), at(100, 99)).unwrap();
    let marcher = w.spawn_militia(PlayerId(0), at(101, 100)).unwrap();
    let beyond = w.spawn_militia(PlayerId(0), at(100, 103)).unwrap();

    w.issue_stance(PlayerId(0), &[hold], CombatStance::StandGround)
        .unwrap();
    w.issue_stance(PlayerId(0), &[passive], CombatStance::NoAttack)
        .unwrap();
    w.issue_move(marcher, at(80, 100)).unwrap();
    w.issue_attack(PlayerId(1), source, victim).unwrap();

    ticks_until(&mut w, 80, |w| w.unit(victim).unwrap().last_hit.is_some());
    assert_eq!(w.unit(helper).unwrap().attack_target, Some(source));
    for id in [hold, passive, marcher, beyond] {
        assert_eq!(w.unit(id).unwrap().attack_target, None, "{id:?}");
    }
}
