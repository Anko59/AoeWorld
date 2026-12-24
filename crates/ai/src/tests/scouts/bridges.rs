//! `ai/tests/test_bridges.py`: the optional local crossing heuristic.
use aoe_sdk::{Age, BuildingKind, CommandResult, Order, UnitKind};

use crate::blackboard::Blackboard;
use crate::brain;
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

#[test]
fn test_optional_bridge_orders_use_a_reachable_villager_and_span_cost() {
    let world = setup(200);
    let config = enabled();
    let mut board = Blackboard::default();
    let (outcome, seat) = with_context(&world, &[], &mut board, &config, |ctx| {
        let manager = BridgeManager::default();
        manager.step(ctx).expect("within budget");
        let (spent, busy, sent) = (ctx.spent, ctx.busy.clone(), ctx.orders);
        manager.step(ctx).expect("within budget");
        (spent, busy, sent, ctx.orders)
    });
    let bridges = seat.bridges();
    assert_eq!(bridges.len(), 1);
    let (builders, from, to) = &bridges[0];
    assert_eq!(builders.len(), 1);
    assert_eq!((*from, *to), ((65, 50), (70, 50)));
    assert_eq!(outcome.0, [0, 100, 0, 20]);
    assert!(outcome.1.contains(&builders[0]));
    assert_eq!(outcome.2, outcome.3, "cooldown bounds repeated decisions");
}

#[test]
fn test_bridge_heuristic_respects_resources_and_known_sites() {
    assert!(bridges_of(&setup(0), &enabled()).bridges().is_empty());
    let mut world = setup(200);
    world.bridge_site_fn = Some(Box::new(|_, _| None));
    assert!(bridges_of(&world, &enabled()).bridges().is_empty());
}

#[test]
fn test_bridge_refusals_release_the_plan_and_builder() {
    for result in [
        CommandResult::RejectedInvalidPlacement,
        CommandResult::RejectedWorldLimit,
    ] {
        let world = setup(200);
        let config = enabled();
        let mut board = Blackboard::default();
        let (done, _) = with_context(&world, &[], &mut board, &config, |ctx| {
            BridgeManager::default().step(ctx)
        });
        done.expect("the order budget holds");
        let tracked = board
            .tracked
            .values()
            .next()
            .cloned()
            .expect("the bridge order is tracked");
        with_context(&world, &[], &mut board, &config, |ctx| {
            brain::on_rejected(ctx, &tracked, result);
        });
        assert!(board.plans.is_empty());
        assert!(board.builders.is_empty());
    }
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
fn test_the_decision_reserves_an_order_for_the_bridge() {
    let (_, seat) = crate::tests::play::play_fresh(&castle(setup(200)));
    assert_eq!(seat.bridges().len(), 1);
}

#[test]
fn test_a_target_the_army_could_not_reach_is_bridged_not_the_nearest_building() {
    let mut world = setup(200);
    world
        .enemy_buildings
        .push(foreign_building(800, BuildingKind::House, (62, 50)));
    // The nearest enemy building is on our bank; the army gave up on the Town
    // Center across the river.
    assert!(bridges_of(&world, &enabled()).bridges().is_empty());
    let mut board = Blackboard::default();
    board.cool("target:900", 0, 100_000);
    let (done, seat) = with_context(&world, &[], &mut board, &enabled(), |ctx| {
        BridgeManager::default().step(ctx)
    });
    done.expect("the order budget holds");
    assert_eq!(seat.bridges().len(), 1);
}

#[test]
fn test_a_bridge_that_leads_away_from_the_target_is_not_built() {
    let mut world = setup(200);
    world.bridge_site_fn = Some(Box::new(|_, _| Some(((65, 50), (55, 50)))));
    assert!(bridges_of(&world, &enabled()).bridges().is_empty());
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

#[test]
fn test_water_before_the_army_trains_engineers_up_to_two() {
    let trained = |engineers: u32| {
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
        // Out of reach of the bank, so the villager still builds.
        for id in 0..engineers {
            world
                .units
                .push(unit_of(300 + id, UnitKind::Engineer, (80, 50)));
        }
        world.route_fn = Some(Box::new(|from, to| {
            (to.0 <= 65 && from.0 <= 65).then(|| vec![from, to])
        }));
        let seat = bridges_of(&world, &enabled());
        assert_eq!(seat.bridges().len(), 1);
        seat.orders
            .iter()
            .filter(|order| {
                matches!(
                    order,
                    Order::Train {
                        kind: UnitKind::Engineer,
                        ..
                    }
                )
            })
            .count()
    };
    assert_eq!([trained(0), trained(1), trained(2)], [1, 1, 0]);
}
