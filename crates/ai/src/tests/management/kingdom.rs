//! The management cases of `ai/tests/scaling/test_kingdom.py`: the kingdom
//! grows with its living settlements, and its managers are paid and seated.
use aoe_sdk::{BuildingKind, Order, UnitKind};

use super::{Sent, kingdom, seated};
use crate::brain::Brain;
use crate::config::Config;
use crate::play::management::ManagementManager;

use crate::tests::fake::{Recorder, enemy, foreign_building, unit_of};

fn town_center_builds(tape: &super::Tape) -> Vec<(BuildingKind, (i32, i32))> {
    tape.orders()
        .iter()
        .filter_map(|order| match order {
            Order::Build {
                kind: BuildingKind::TownCenter,
                origin,
                ..
            } => Some((BuildingKind::TownCenter, (origin.x, origin.y))),
            _ => None,
        })
        .collect()
}

#[test]
fn test_the_last_town_center_is_rebuilt_with_a_small_surviving_workforce() {
    let mut realm = kingdom(3, 1);
    let tape = realm.tape();
    let mut ctx = realm.ctx();
    ctx.buildings.retain(|b| b.kind != BuildingKind::TownCenter);
    ctx.center = None;
    ManagementManager::default()
        .step(&mut ctx)
        .expect("the order budget holds");
    assert!(!town_center_builds(&tape).is_empty());
}

#[test]
fn test_a_seated_steward_gets_its_training_switch_turned_on_without_order_spam() {
    let mut realm = kingdom(40, 1);
    realm.world.buildings[0].garrison = vec![(900, UnitKind::Steward, 50, 50)];
    let tape = realm.tape();
    let mut ctx = realm.ctx();
    let mut manager = ManagementManager::default();
    manager.step(&mut ctx).expect("the order budget holds");
    let first = tape.orders().steward_settings();
    assert!(!first.is_empty());
    assert!(first[0].3, "training is switched on");
    ctx.tick += 20;
    manager.step(&mut ctx).expect("the order budget holds");
    assert_eq!(tape.orders().steward_settings().len(), first.len());
}

#[test]
fn test_large_armies_keep_commands_bounded_and_leave_the_economy_a_turn() {
    let mut realm = kingdom(60, 2);
    realm
        .economy()
        .researched
        .extend([aoe_sdk::Tech::Crossbowman, aoe_sdk::Tech::Pikeman]);
    realm
        .world
        .units
        .extend((0..1000).map(|i| unit_of(3000 + i, UnitKind::Spearman, (60, 60))));
    realm.world.enemies = vec![enemy(9000, UnitKind::Militia, (65, 65))];
    let mut seat = Recorder::default();
    Brain::new(Config::default()).decide(&realm.world, &[], &mut seat);
    assert!(
        seat.orders.len() <= 40,
        "two decisions/s must stay below the 100 orders/s server budget: {}",
        seat.orders.len()
    );
    assert!(
        seat.orders.iter().any(|o| matches!(
            o,
            Order::Train { .. } | Order::Gather { .. } | Order::Build { .. }
        )),
        "combat cannot starve development"
    );
}

#[test]
fn test_a_vassal_is_enabled_and_given_workers_for_ordinary_fortification() {
    let mut realm = kingdom(60, 1);
    realm.world.enemy_buildings = vec![foreign_building(999, BuildingKind::Barracks, (130, 80))];
    realm.push_building(seated(
        950,
        BuildingKind::Castle,
        (65, 65),
        (951, UnitKind::Vassal),
    ));
    let tape = realm.tape();
    let mut ctx = realm.ctx();
    ManagementManager::default()
        .step(&mut ctx)
        .expect("the order budget holds");
    let orders = tape.orders();
    assert!(orders.vassal_settings().contains(&(951, [65, 35, 65])));
    let reserved = ctx
        .board
        .vassal_workers
        .get(&950)
        .cloned()
        .unwrap_or_default();
    assert!(!reserved.is_empty());
    assert!(
        orders
            .gathers()
            .iter()
            .all(|(unit, _)| !reserved.contains(unit))
    );
}

#[test]
fn decision_counts_match_a_full_scan_including_queues_and_foundations() {
    let mut realm = kingdom(12, 2);
    for kind in BuildingKind::CODES {
        let mut b = super::building(1000 + kind as u32, kind, (20, 20));
        b.complete = false;
        realm.world.buildings.push(b);
    }
    realm.world.buildings[0].queued_units = vec![UnitKind::Villager; 3];
    for complete in [false, true] {
        realm.world.buildings.last_mut().unwrap().complete = complete;
        let ctx = realm.ctx();
        for kind in BuildingKind::CODES {
            for finished in [false, true] {
                let expected = ctx
                    .buildings
                    .iter()
                    .filter(|b| b.kind == kind && (!finished || b.complete))
                    .count();
                assert_eq!(
                    ctx.count(kind, finished),
                    expected,
                    "{kind:?}, finished {finished}"
                );
            }
        }
        let queued = ctx
            .buildings
            .iter()
            .map(|b| b.queued_units.len() as u32)
            .sum::<u32>();
        let economy = ctx.economy.as_ref().unwrap();
        assert_eq!(ctx.queued, queued);
        assert_eq!(
            ctx.free_population(),
            i64::from(economy.population_cap) - i64::from(economy.population) - i64::from(queued)
        );
    }
}

#[test]
fn roster_edits_invalidate_counts_even_when_the_length_stays_the_same() {
    let mut realm = kingdom(3, 1);
    let mut ctx = realm.ctx();
    let town = BuildingKind::TownCenter;
    assert_eq!(ctx.count(town, true), 1);
    ctx.buildings
        .iter_mut()
        .find(|b| b.kind == town)
        .unwrap()
        .complete = false;
    assert_eq!(ctx.count(town, true), 0);
    assert_eq!(ctx.count(town, false), 1);
    ctx.buildings.retain(|b| b.kind != town);
    assert_eq!(ctx.count(town, false), 0);
}
