//! Feudal values and interactions, independently pinned to the licensed DE dat.
use super::*;
use crate::{Age, Stockpile, Tech, UnitKind};

pub(super) fn feudal(w: &mut GameWorld) {
    w.economy.players.insert(
        PlayerId(0),
        crate::PlayerEconomy {
            reserve: Default::default(),
            player: PlayerId(0),
            stockpile: Stockpile {
                food: 10000,
                wood: 10000,
                gold: 10000,
                stone: 10000,
            },
            population_used: 0,
            upkeep_remainder: 0,
            upkeep_shortage: false,
            upkeep_slow_ticks: 0,
            wood_remainder: 0,
            wood_short_seconds: 0,
            population_cap: 200,
            age: Age::Feudal,
            researched: Tech::FeudalAge.bit(),
            market_prices: crate::MarketPrices::default(),
        },
    );
}

#[test]
fn ranged_attack_stays_at_range_and_damage_waits_for_travel() {
    let mut w = world();
    let archer = w
        .spawn_kind(PlayerId(0), UnitKind::Archer, at(100, 100))
        .unwrap();
    let victim = w.spawn_villager(PlayerId(1), at(104, 100)).unwrap();
    w.issue_attack(PlayerId(0), archer, victim).unwrap();
    w.advance();
    assert_eq!(w.unit(victim).unwrap().hp, 25);
    assert_eq!(w.projectiles().count(), 1);
    assert_eq!(w.unit(archer).unwrap().position, at(100, 100));
    advance(&mut w, 12);
    assert_eq!(w.unit(victim).unwrap().hp, 21);
    assert_eq!(w.projectiles().count(), 0);
}

#[test]
fn unseen_targets_cannot_be_shot_and_projectile_projection_obeys_current_fog() {
    let mut w = world();
    let a = w
        .spawn_kind(PlayerId(0), UnitKind::Archer, at(100, 100))
        .unwrap();
    let b = w.spawn_villager(PlayerId(1), at(104, 100)).unwrap();
    w.issue_attack(PlayerId(0), a, b).unwrap();
    w.advance();
    assert_eq!(w.visible_projectiles(PlayerId(2)).count(), 0);
    assert_eq!(w.visible_projectiles(PlayerId(0)).count(), 1);
    w.update_observer(a, None);
    assert_eq!(w.visible_projectiles(PlayerId(0)).count(), 0);
    assert!(w.issue_attack(PlayerId(0), a, b).is_err());
}

#[test]
fn man_at_arms_upgrades_living_units_preserving_damage_and_future_training() {
    let mut w = world();
    feudal(&mut w);
    let id = w.spawn_militia(PlayerId(0), at(100, 100)).unwrap();
    w.units[w.lookup[&id]].state.hp = 30;
    w.complete_research(PlayerId(0), Tech::ManAtArms, &mut Vec::new());
    let u = w.unit(id).unwrap();
    assert_eq!((u.kind, u.hp, u.max_hp), (UnitKind::ManAtArms, 35, 45));
    let fresh = w.spawn_militia(PlayerId(0), at(110, 100)).unwrap();
    assert_eq!(w.unit(fresh).unwrap().kind, UnitKind::ManAtArms);
}
