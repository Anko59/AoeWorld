//! `ai/tests/test_bridges.py`: the optional local crossing heuristic.
use aoe_sdk::{Age, BuildingKind, Order, UnitKind};

use crate::blackboard::Blackboard;

use crate::config::Config;
use crate::play::bridges::BridgeManager;
use crate::tests::fake::{
    FakeWorld, Recorder, base, building, economy, foreign_building, unit_of, with_context,
};
use crate::view::Economy;

/// `setup`: a militia west of a river, an enemy Town Center east of it, and a
/// bridge site across the river at (65, 50)-(70, 50).
fn setup(stone: u32) -> FakeWorld {
    let (mut units, buildings) = base(2);
    units.push(unit_of(200, UnitKind::Militia, (60, 50)));
    let mut world = FakeWorld::new(units, buildings);
    world.economy = Some(Economy {
        wood: 500,
        stone,
        age: Age::Feudal,
        ..economy()
    });
    world.enemy_buildings = vec![foreign_building(900, BuildingKind::TownCenter, (90, 50))];
    world.route_fn = Some(Box::new(|from, to| (to.0 <= 65).then(|| vec![from, to])));
    world.frontier_fn = Some(Box::new(|_, _| Some((65, 50))));
    world.bridge_site_fn = Some(Box::new(|_, _| Some(((65, 50), (70, 50)))));
    world
}

fn enabled() -> Config {
    Config::default()
}

fn bridges_of(world: &FakeWorld, config: &Config) -> Recorder {
    let mut board = Blackboard::default();
    let (done, seat) = with_context(world, &[], &mut board, config, |ctx| {
        BridgeManager::default().step(ctx)
    });
    done.expect("the order budget holds");
    seat
}

fn castle(mut world: FakeWorld) -> FakeWorld {
    world.economy = world.economy.map(|e| Economy {
        age: Age::Castle,
        ..e
    });
    world
}

#[test]
fn test_a_castle_age_seat_bridges_to_a_target_across_the_water() {
    let seat = bridges_of(&castle(setup(200)), &enabled());
    assert_eq!(seat.bridges().len(), 1);
}

#[test]
fn test_engineers_lay_the_bridge_and_leave_the_villagers_at_work() {
    let mut world = castle(setup(200));
    for id in [300, 301] {
        world.units.push(unit_of(id, UnitKind::Engineer, (60, 48)));
    }
    let seat = bridges_of(&world, &enabled());
    assert_eq!(seat.bridges().len(), 1);
    assert_eq!(seat.bridges()[0].0, [300, 301]);
}

/// A Castle Age realm that can pay an Engineer, and `engineers` it has.
fn workshop(engineers: u32) -> FakeWorld {
    let mut world = castle(setup(200));
    world
        .buildings
        .push(building(510, BuildingKind::SiegeWorkshop, (54, 54)));
    world.economy = world.economy.map(|e| Economy {
        food: 500,
        gold: 500,
        population_cap: 50,
        ..e
    });
    for id in 0..engineers {
        world
            .units
            .push(unit_of(300 + id, UnitKind::Engineer, (60, 48)));
    }
    world
}

fn trained(seat: &Recorder) -> usize {
    let engineer = |order: &&Order| {
        matches!(
            order,
            Order::Train {
                kind: UnitKind::Engineer,
                ..
            }
        )
    };
    seat.orders.iter().filter(engineer).count()
}

#[test]
fn test_water_before_the_army_trains_engineers_up_to_two() {
    let orders = [0, 1, 2].map(|engineers| {
        let seat = bridges_of(&workshop(engineers), &enabled());
        (trained(&seat), seat.bridges().len())
    });
    assert_eq!(orders, [(1, 1), (1, 1), (0, 1)]);
}

#[test]
fn test_one_decision_trains_the_engineer_and_still_sends_the_villager() {
    let (_, seat) = crate::tests::play::play_fresh(&workshop(0));
    assert_eq!((trained(&seat), seat.bridges().len()), (1, 1));
}

#[test]
fn a_standing_crossing_needs_neither_a_new_bridge_nor_an_engineer() {
    let mut world = workshop(0);
    world.route_fn = Some(Box::new(|from, to| Some(vec![from, to])));
    let seat = bridges_of(&world, &enabled());
    assert_eq!((trained(&seat), seat.bridges().len()), (0, 0));
}

#[test]
fn the_bridge_crew_leaves_another_captains_engineer_in_ranks() {
    let mut world = workshop(2);
    world
        .units
        .iter_mut()
        .find(|u| u.id == 300)
        .unwrap()
        .commanded_by = Some(120);
    let seat = bridges_of(&world, &enabled());
    assert_eq!(seat.bridges()[0].0, [301]);
}
