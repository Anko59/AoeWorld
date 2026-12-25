//! `ai/tests/test_management.py`: Stewards, Vassals and Generals are trained,
//! seated and led.
use aoe_sdk::{BuildingKind, GeneralState, Order, UnitKind};

use super::{Sent, Tape, castle_base, castle_stock, world_of};
use crate::blackboard::Blackboard;
use crate::brain::Brain;
use crate::config::Config;
use crate::context::Context;
use crate::play::combat::CombatManager;
use crate::play::management::ManagementManager;
use crate::tests::fake::{FakeWorld, building, foreign_building, unit_of, with_context};
use crate::tests::play::play;
use crate::view::{Building, Economy, Unit};

fn rich() -> Economy {
    castle_stock((3000, 900, 3000, 900), 70, 150)
}

fn general(army: u16, state: GeneralState, tile: (i32, i32)) -> Unit {
    Unit {
        army_size: Some(army),
        general_state: Some(state),
        ..unit_of(902, UnitKind::General, tile)
    }
}

fn play_new(world: &FakeWorld, config: Config) -> (Brain, crate::tests::fake::Recorder) {
    let mut brain = Brain::new(config);
    let seat = play(world, &mut brain, &[]);
    (brain, seat)
}

#[test]
fn test_a_castle_is_raised_with_stone_and_hosts_a_vassal_then_a_general() {
    let (units, mut buildings) = castle_base(40, 24);
    let enemies = vec![foreign_building(800, BuildingKind::Barracks, (130, 80))];
    let config = Config {
        castles: 1,
        vassals: 1,
        generals: 1,
        ..Config::default()
    };
    let decide = |buildings: &[Building]| {
        let mut world = world_of(units.clone(), buildings.to_vec(), rich());
        world.enemy_buildings = enemies.clone();
        play_new(&world, config.clone()).1
    };
    let seat = decide(&buildings);
    assert!(
        seat.orders
            .builds()
            .iter()
            .any(|(kind, _)| *kind == BuildingKind::Castle)
    );
    buildings.push(building(700, BuildingKind::Castle, (80, 60)));
    assert!(
        decide(&buildings)
            .orders
            .trains()
            .contains(&(700, UnitKind::Vassal))
    );
    let last = buildings.len() - 1;
    buildings[last].garrison = vec![(901, UnitKind::Vassal, 80, 60)];
    assert!(
        decide(&buildings)
            .orders
            .trains()
            .contains(&(700, UnitKind::General))
    );
}

#[test]
fn test_a_new_general_gets_train_and_mix_and_marches_a_big_army_at_the_enemy() {
    let (mut units, buildings) = castle_base(40, 24);
    units.push(general(40, GeneralState::Idle, (60, 60)));
    let mut world = world_of(units, buildings, rich());
    world.enemy_buildings = vec![foreign_building(800, BuildingKind::House, (200, 200))];
    let config = Config {
        generals: 1,
        general_attack_army: 30,
        ..Config::default()
    };
    let (_, seat) = play_new(&world, config);
    assert!(seat.orders.general_trains().contains(&(902, true)));
    assert_eq!(seat.orders.general_mixes().first(), Some(&902));
    assert!(seat.orders.moves().iter().all(|(unit, _)| *unit != 902));
    let ordered: Vec<_> = seat
        .orders
        .formation_moves()
        .into_iter()
        .filter(|(members, ..)| members == &[902])
        .collect();
    assert_eq!(ordered.len(), 1, "{:?}", seat.orders);
    assert!(ordered[0].2, "the General marches by attack move");
}

#[test]
fn test_soldiers_a_general_leads_get_no_orders_from_the_ai() {
    let (mut units, buildings) = castle_base(40, 0);
    let led: Vec<Unit> = (0..12)
        .map(|i| Unit {
            commanded_by: Some(902),
            ..unit_of(950 + i, UnitKind::Spearman, (70, 70))
        })
        .collect();
    units.extend(led.clone());
    let (_, seat) = play_new(&world_of(units, buildings, rich()), Config::default());
    let mut moved: Vec<u32> = seat.orders.moves().iter().map(|m| m.0).collect();
    moved.extend(
        seat.orders
            .formation_moves()
            .into_iter()
            .flat_map(|(members, ..)| members),
    );
    assert!(led.iter().all(|soldier| !moved.contains(&soldier.id)));
}

#[test]
fn test_a_general_who_lost_soldiers_after_a_full_army_gets_train_again() {
    let (mut units, buildings) = castle_base(40, 24);
    units.push(general(100, GeneralState::Idle, (60, 60)));
    let config = Config {
        generals: 1,
        ..Config::default()
    };
    let mut world = world_of(units, buildings, rich());
    let (mut brain, seat) = play_new(&world, config);
    assert!(!seat.orders.general_trains().is_empty());
    world.units.last_mut().expect("the General").army_size = Some(60);
    world.tick += 40 * 20;
    let seat = play(&world, &mut brain, &[]);
    assert!(seat.orders.general_trains().contains(&(902, true)));
}

#[test]
fn test_a_general_recalls_by_attack_move_after_their_soldiers_finish_fighting() {
    let (mut units, buildings) = castle_base(40, 0);
    units.push(general(40, GeneralState::Marching, (120, 120)));
    units.push(Unit {
        commanded_by: Some(902),
        attack_target: Some(904),
        ..unit_of(903, UnitKind::Spearman, (120, 119))
    });
    let world = world_of(units, buildings, rich());
    let (mut brain, _) = play_new(&world, Config::default());
    brain.board.raid_tile = Some((53, 52));
    brain.board.raid_until = world.tick as i64 + 100;
    let mut seat = Tape::default();
    let sent = seat.clone();
    let mut ctx = Context::new(&world, &[], &mut brain.board, &brain.config, &mut seat);
    let combat = CombatManager::default();

    ManagementManager::default()
        .lead(&mut ctx, &combat)
        .expect("the order budget holds");
    assert!(sent.orders().is_empty());
    for soldier in ctx.led.iter_mut() {
        soldier.attack_target = None;
    }
    ManagementManager::default()
        .lead(&mut ctx, &combat)
        .expect("the order budget holds");

    let moves = sent.orders().formation_moves();
    assert_eq!(moves.len(), 1, "{moves:?}");
    assert_eq!(moves[0].0, vec![902]);
    assert!(moves[0].2, "the recall is an attack move");
}

#[test]
fn only_idle_stewards_without_an_order_or_a_roof_walk_to_a_free_town_center() {
    let mut buildings: Vec<Building> = [(500, 50), (501, 120), (502, 190)]
        .map(|(id, x)| building(id, BuildingKind::TownCenter, (x, 50)))
        .to_vec();
    let mut barracks = building(600, BuildingKind::Barracks, (60, 80));
    barracks.garrison = vec![(913, UnitKind::Steward, 50, 50)];
    buildings.push(barracks);
    let steward = |id: u32| unit_of(id, UnitKind::Steward, (118, 52));
    // 911 has an order already, 912 is dead, 913 shelters and 914 walks.
    let mut others: Vec<Unit> = (911..915).map(steward).collect();
    others[1].alive = false;
    others[3].idle = false;
    let config = Config::default();
    let nobody: Vec<(u32, u32)> = Vec::new();
    for expected in [nobody, vec![(910, 501), (915, 500)]] {
        let waiting = expected.iter().map(|&(id, _)| steward(id));
        let units = others.iter().cloned().chain(waiting).collect();
        let world = world_of(units, buildings.clone(), rich());
        let mut board = Blackboard::default();
        let (done, seat) = with_context(&world, &[], &mut board, &config, |ctx| {
            ctx.busy.insert(911);
            ManagementManager::default().seat(ctx, UnitKind::Steward, BuildingKind::TownCenter)
        });
        done.expect("the order budget holds");
        let sent: Vec<(u32, u32)> = seat
            .orders
            .iter()
            .filter_map(|order| match order {
                Order::Garrison { unit, building } => Some((unit.0, building.0)),
                _ => None,
            })
            .collect();
        assert_eq!(sent, expected);
        assert_eq!(seat.orders.len(), expected.len());
        assert_eq!(board.seated.into_iter().collect::<Vec<_>>(), expected);
    }
}

#[test]
fn a_general_too_weak_to_attack_comes_home_from_far_away() {
    let (mut units, buildings) = castle_base(40, 0);
    let far = (250, 250);
    units.push(general(20, GeneralState::Idle, far));
    let (_, seat) = play_new(&world_of(units, buildings, rich()), Config::default());
    let mut goals: Vec<(i32, i32)> = seat
        .orders
        .moves()
        .into_iter()
        .filter(|(unit, _)| *unit == 902)
        .map(|(_, to)| to)
        .collect();
    goals.extend(
        seat.orders
            .formation_moves()
            .into_iter()
            .filter(|(members, ..)| members == &[902])
            .map(|(_, to, _)| to),
    );
    assert!(
        goals.iter().any(|to| to.0 < far.0 && to.1 < far.1),
        "expected a march toward home, got {goals:?}"
    );
}
