//! `ai/tests/test_management.py`: Stewards, Vassals and Captains are trained,
//! seated and led.
use aoe_sdk::{BuildingKind, CaptainState, Order, UnitKind};

use super::{Sent, castle_base, castle_stock, world_of};
use crate::blackboard::Blackboard;
use crate::brain::Brain;
use crate::config::Config;

use crate::play::management::ManagementManager;
use crate::tests::fake::{FakeWorld, building, foreign_building, unit_of, with_context};
use crate::tests::play::play;
use crate::view::{Building, Economy, Unit};

fn rich() -> Economy {
    castle_stock((3000, 900, 3000, 900), 70, 150)
}

fn captain(army: u16, state: CaptainState, tile: (i32, i32)) -> Unit {
    Unit {
        army_size: Some(army),
        captain_state: Some(state),
        ..unit_of(902, UnitKind::Captain, tile)
    }
}

fn play_new(world: &FakeWorld, config: Config) -> (Brain, crate::tests::fake::Recorder) {
    let mut brain = Brain::new(config);
    let seat = play(world, &mut brain, &[]);
    (brain, seat)
}

#[test]
fn test_a_new_captain_gets_train_and_mix_and_marches_a_big_army_at_the_enemy() {
    let (mut units, buildings) = castle_base(40, 24);
    units.push(captain(40, CaptainState::Idle, (60, 60)));
    let mut world = world_of(units, buildings, rich());
    world.enemy_buildings = vec![foreign_building(800, BuildingKind::House, (200, 200))];
    let config = Config {
        captains: 1,
        captain_attack_army: 30,
        ..Config::default()
    };
    let (_, seat) = play_new(&world, config);
    assert!(seat.orders.captain_trains().contains(&(902, true)));
    assert_eq!(seat.orders.captain_mixes().first(), Some(&902));
    assert!(seat.orders.moves().iter().all(|(unit, _)| *unit != 902));
    let ordered: Vec<_> = seat
        .orders
        .formation_moves()
        .into_iter()
        .filter(|(members, ..)| members == &[902])
        .collect();
    assert_eq!(ordered.len(), 1, "{:?}", seat.orders);
    assert!(ordered[0].2, "the Captain marches by attack move");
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
fn a_depleted_army_is_not_ordered_back_home() {
    let (mut units, buildings) = castle_base(40, 24);
    units.push(captain(3, CaptainState::Idle, (150, 150)));
    let world = world_of(units, buildings, rich());
    let config = Config {
        captains: 1,
        captain_attack_army: 30,
        ..Config::default()
    };
    let (_, seat) = play_new(&world, config);
    assert!(seat.orders.moves().iter().all(|(unit, _)| *unit != 902));
    assert!(
        seat.orders
            .formation_moves()
            .iter()
            .all(|(units, ..)| !units.contains(&902))
    );
}

#[test]
fn losses_in_the_field_do_not_strand_an_attack_between_march_orders() {
    let (mut units, buildings) = castle_base(40, 24);
    units.push(captain(3, CaptainState::Idle, (150, 150)));
    let mut world = world_of(units, buildings, rich());
    world.enemy_buildings = vec![foreign_building(800, BuildingKind::House, (180, 180))];
    let mut board = Blackboard::default();
    board.captains_marching.insert(902);
    let (done, seat) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        ManagementManager::default().lead(ctx, &crate::play::combat::CombatManager::default())
    });
    done.unwrap();
    assert!(
        seat.orders
            .formation_moves()
            .iter()
            .any(|(ids, to, attack)| { ids == &[902] && *attack && to.0 > 150 && to.1 > 150 })
    );
}
