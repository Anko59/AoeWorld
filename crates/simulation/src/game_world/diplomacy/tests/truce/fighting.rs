use super::*;
use crate::{BuildingKind, UnitKind};
use aoe_core::{CombatStance, DealAction, DealTerms};

/// A player accepts peace while the previous tick's shots and orders are live.
fn sign(w: &mut GameWorld) {
    let terms = DealTerms {
        stance: Some(DiplomaticStance::Neutral),
        truce_seconds: 1,
        ..Default::default()
    };
    w.deal_order(FIRST, SECOND, DealAction::Offer(terms))
        .unwrap();
    let offer = w.open_deals(SECOND).next().unwrap().id;
    w.deal_order(SECOND, FIRST, DealAction::Accept { offer })
        .unwrap();
    assert!(w.truce_until(FIRST, SECOND).is_some());
}

fn stopped(w: &GameWorld, id: EntityId) {
    let unit = w.unit(id).unwrap();
    assert_eq!(unit.attack_target, None);
    assert!(!w.combat.attackers.contains_key(&id));
    assert!(!unit.moving && !unit.planning);
    assert_eq!(w.movement_failure(id), None);
}

fn check_peace(w: &mut GameWorld, ids: &[EntityId]) {
    let before: Vec<_> = ids.iter().map(|&id| w.unit(id).unwrap().hp).collect();
    for &id in ids {
        stopped(w, id);
    }
    for _ in 0..200 {
        w.advance();
        for (&id, &hp) in ids.iter().zip(&before) {
            let unit = w.unit(id).unwrap();
            assert_eq!(unit.hp, hp);
            assert_eq!(unit.attack_target, None);
            assert_eq!(w.movement_failure(id), None);
        }
    }
    assert!(w.truce_until(FIRST, SECOND).is_none());
    for (a, b) in [(FIRST, SECOND), (SECOND, FIRST)] {
        assert_eq!(w.diplomatic_stance(a, b), DiplomaticStance::Neutral);
    }
}

#[test]
fn melee_breaks_off_on_acceptance_and_needs_a_fresh_order_to_attack_neutrals() {
    let mut w = world();
    let (a, b) = duel(&mut w);
    w.issue_attack(FIRST, a, b).unwrap();
    w.issue_attack(SECOND, b, a).unwrap();
    let full = w.unit(a).unwrap().hp;
    run(&mut w, 2);
    assert!(w.unit(a).unwrap().hp < full && w.unit(b).unwrap().hp < full);
    sign(&mut w);
    assert!(w.issue_attack(FIRST, a, b).is_err());
    check_peace(&mut w, &[a, b]);
    w.issue_attack(FIRST, a, b).unwrap();
    assert_eq!(w.unit(a).unwrap().attack_target, Some(b));
}

#[test]
fn peace_disarms_an_arrow_and_a_stone_in_flight_even_after_reloading() {
    for (kind, distance) in [(UnitKind::Archer, 4), (UnitKind::Mangonel, 6)] {
        let mut w = world();
        let shooter = w.spawn_kind(FIRST, kind, at(100, 100)).unwrap();
        let target = w
            .spawn_kind(SECOND, UnitKind::Knight, at(100 + distance, 100))
            .unwrap();
        w.issue_stance(SECOND, &[target], CombatStance::NoAttack)
            .unwrap();
        w.issue_attack(FIRST, shooter, target).unwrap();
        w.advance();
        assert!(
            w.projectiles()
                .any(|p| p.attacker == shooter && p.target == target)
        );
        sign(&mut w);
        assert!(w.projectiles().next().is_none());
        let save = w.snapshot([0; 32]).unwrap();
        let mut loaded = GameWorld::new(w.config()).unwrap();
        loaded.restore_snapshot(&save, [0; 32], &|| false).unwrap();
        assert_eq!(w.canonical_hash(), loaded.canonical_hash());
        check_peace(&mut loaded, &[shooter, target]);
        check_peace(&mut w, &[shooter, target]);
        assert_eq!(w.canonical_hash(), loaded.canonical_hash());
    }
}

#[test]
fn siege_fire_against_a_third_realm_spares_truce_partners_in_the_blast() {
    let mut w = world();
    w.set_fog_disabled(true);
    let third = PlayerId(2);
    let shooter = w
        .spawn_kind(FIRST, UnitKind::Mangonel, at(100, 100))
        .unwrap();
    let target = w.spawn_kind(third, UnitKind::Knight, at(105, 100)).unwrap();
    let beside = w
        .spawn_kind(SECOND, UnitKind::Knight, at(105, 101))
        .unwrap();
    for (owner, id) in [(third, target), (SECOND, beside)] {
        w.issue_stance(owner, &[id], CombatStance::NoAttack)
            .unwrap();
    }
    let full = w.unit(beside).unwrap().hp;
    w.issue_attack(FIRST, shooter, target).unwrap();
    w.advance();
    w.agree_truce(FIRST, SECOND, 100).unwrap();
    assert!(w.projectiles().any(|p| p.target == target));
    run(&mut w, 30);
    assert!(w.unit(target).unwrap().hp < full);
    assert_eq!(w.unit(beside).unwrap().hp, full);
}

#[test]
fn a_tower_and_an_occupied_town_forget_a_manual_target_during_reload() {
    for kind in [BuildingKind::WatchTower, BuildingKind::TownCenter] {
        let mut w = world();
        w.set_fog_disabled(true);
        let side = kind.rules().side;
        let tower = w
            .insert_building(FIRST, kind, TileRect::from_xywh(100, 100, side, side), true)
            .unwrap();
        if kind == BuildingKind::TownCenter {
            let worker = w.spawn_villager(FIRST, at(99, 100)).unwrap();
            w.issue_garrison(FIRST, worker, tower).unwrap();
            run(&mut w, 5);
        }
        let target = w.spawn_militia(SECOND, at(106, 100)).unwrap();
        w.issue_stance(SECOND, &[target], CombatStance::NoAttack)
            .unwrap();
        w.issue_attack(FIRST, tower, target).unwrap();
        w.advance();
        assert!(w.projectiles().any(|p| p.attacker == tower));
        let fired = w.route_metrics.building_volleys;
        sign(&mut w);
        assert!(!w.combat.tower_targets.contains_key(&tower));
        assert!(w.projectiles().next().is_none());
        check_peace(&mut w, &[target]);
        assert_eq!(w.route_metrics.building_volleys, fired);
    }
}

#[test]
fn neither_army_follows_a_cancelled_attack_across_the_map() {
    let mut w = world();
    w.set_fog_disabled(true);
    let left = [100, 102, 104].map(|y| w.spawn_militia(FIRST, at(75, y)).unwrap());
    let right = [100, 102, 104].map(|y| w.spawn_militia(SECOND, at(130, y)).unwrap());
    w.issue_player_attack(FIRST, &left, right[0]).unwrap();
    w.issue_player_attack(SECOND, &right, left[0]).unwrap();
    run(&mut w, 5);
    let ids = [left, right].concat();
    let positions = |w: &GameWorld| {
        ids.iter()
            .map(|&id| w.unit(id).unwrap().position)
            .collect::<Vec<_>>()
    };
    let before = positions(&w);
    assert!(
        ids.iter()
            .all(|&id| w.unit(id).unwrap().attack_target.is_some())
    );
    sign(&mut w);
    check_peace(&mut w, &ids);
    assert_eq!(positions(&w), before);
}

#[test]
fn an_unwatched_battle_stops_before_its_next_round() {
    let mut w = world();
    w.set_human_seats(&[PlayerId(5)]);
    w.set_fog_disabled(true);
    let (a, b) = duel(&mut w);
    assert!(w.hold_clash(&[a], &[b]));
    assert!(w.combat.held.holds(a) && w.combat.held.holds(b));
    sign(&mut w);
    check_peace(&mut w, &[a, b]);
    assert_eq!(w.combat.held.battle_count(), 0);
}

#[test]
fn a_captains_order_ends_for_the_whole_army_without_dismissing_it() {
    let mut w = world();
    w.set_fog_disabled(true);
    let soldier = w.spawn_militia(FIRST, at(101, 100)).unwrap();
    let captain = w
        .spawn_kind(FIRST, UnitKind::Captain, at(100, 100))
        .unwrap();
    let enemy = w
        .spawn_kind(SECOND, UnitKind::Knight, at(106, 100))
        .unwrap();
    assert_eq!(w.captain_controller(soldier), Some(captain));
    w.issue_player_attack(FIRST, &[captain], enemy).unwrap();
    // A Captain now sends a formation to clear the place. Sign only
    // when the Captain and his soldier are both engaged.
    for _ in 0..120 {
        w.advance();
        if [soldier, captain]
            .iter()
            .all(|&id| w.unit(id).unwrap().attack_target == Some(enemy))
        {
            break;
        }
    }
    for id in [soldier, captain] {
        assert_eq!(w.unit(id).unwrap().attack_target, Some(enemy));
    }
    sign(&mut w);
    check_peace(&mut w, &[captain, soldier, enemy]);
    assert_eq!(w.captain_controller(soldier), Some(captain));
}
