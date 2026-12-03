//! `ai/tests/test_worker_recovery.py`: the first Barracks budget while Feudal
//! Age researches, and a village that lost its Town Center.
use aoe_sdk::{BuildingKind, ResourceKind, Tech};

use super::{built_kinds, eco, gathers, play_fresh, with_age};
use crate::blackboard::Plan;
use crate::brain::Brain;
use crate::config::Config;
use crate::tests::fake::{FakeWorld, base, building, node};
use crate::view::Building;

#[test]
fn idle_workers_take_reachable_work_when_all_preferred_resources_are_missing() {
    let (units, buildings) = base(3);
    let mut world = FakeWorld::new(units, buildings);
    world.economy = Some(eco(0, 0, 0, 4, 10));
    world.nodes = vec![node(777, ResourceKind::Stone, (55, 52))];

    let (_, seat) = play_fresh(&world);

    assert_eq!(gathers(&seat).len(), 3);
    assert!(gathers(&seat).iter().all(|&(_, resource)| resource == 777));
}

#[test]
fn a_stranded_worker_does_not_spend_every_idle_workers_route_budget() {
    use crate::blackboard::Blackboard;
    use crate::tests::fake::with_context;

    let (units, buildings) = base(2);
    let mut world = FakeWorld::new(units, buildings);
    world.economy = Some(eco(0, 0, 0, 3, 10));
    world.nodes = (0..5)
        .map(|i| node(700 + i, ResourceKind::Wood, (55 + i as i32, 52)))
        .collect();
    world.route_fn = Some(Box::new(|from, to| {
        (from.0 >= 50).then(|| FakeWorld::straight(from, to))
    }));
    let config = Config {
        land_queries_per_decision: 4,
        idle_worker_land_queries: 2,
        ..Config::default()
    };

    let (result, seat) = with_context(&world, &[], &mut Blackboard::default(), &config, |ctx| {
        crate::play::economy::work(ctx)
    });

    result.unwrap();
    assert!(gathers(&seat).iter().any(|&(worker, _)| worker == 2));
}

#[test]
fn idle_workers_can_reach_another_resource_when_preferred_routes_fail() {
    use crate::blackboard::Blackboard;
    use crate::tests::fake::with_context;

    let (units, buildings) = base(2);
    let mut world = FakeWorld::new(units, buildings);
    world.economy = Some(eco(0, 0, 0, 3, 10));
    world.nodes = (0..5)
        .map(|i| node(700 + i, ResourceKind::Wood, (55 + i as i32, 52)))
        .chain([node(777, ResourceKind::Stone, (55, 53))])
        .collect();
    world.route_fn = Some(Box::new(|from, to| {
        (to == (55, 53)).then(|| FakeWorld::straight(from, to))
    }));
    let (result, seat) = with_context(
        &world,
        &[],
        &mut Blackboard::default(),
        &Config::default(),
        crate::play::economy::work,
    );

    result.unwrap();
    assert_eq!(gathers(&seat), [(1, 777), (2, 777)]);
}

#[test]
fn idle_assignment_advances_past_stranded_workers_before_castle_age() {
    use crate::blackboard::Blackboard;
    use crate::tests::fake::with_context;
    use aoe_sdk::UnitKind;

    let (mut units, buildings) = base(18);
    for worker in units.iter_mut().filter(|u| u.kind == UnitKind::Villager) {
        worker.x = if worker.id <= 16 { 49 } else { 60 };
    }
    let mut world = FakeWorld::new(units, buildings);
    world.economy = Some(eco(0, 0, 0, 19, 25));
    world.nodes = vec![node(700, ResourceKind::Wood, (61, 52))];
    world.route_fn = Some(Box::new(|from, to| {
        (from.0 >= 60).then(|| FakeWorld::straight(from, to))
    }));
    world.frontier_fn = Some(Box::new(|_, _| None));
    let (mut board, config) = (Blackboard::default(), Config::default());
    let decide = |world: &FakeWorld, board: &mut Blackboard| {
        let (result, seat) = with_context(world, &[], board, &config, crate::play::economy::work);
        result.unwrap();
        gathers(&seat)
    };

    assert!(decide(&world, &mut board).is_empty());
    world.tick += 10;

    assert!(decide(&world, &mut board).contains(&(17, 700)));
}

#[test]
fn idle_workers_off_camera_get_a_terrain_survey_before_castle_age() {
    let (units, buildings) = base(6);
    let mut world = FakeWorld::new(units, buildings);
    world.known_fn = Some(Box::new(|_| false));
    world.route_fn = Some(Box::new(|_, _| None));
    world.frontier_fn = Some(Box::new(|_, _| None));
    world.economy = Some(eco(0, 0, 0, 7, 10));
    let (mut brain, _) = play_fresh(&world);
    assert!(brain.board.worker_view_until > world.tick as i64);

    world.tick = brain.board.worker_view_until as u64;
    super::play(&world, &mut brain, &[]);
    assert_eq!(brain.board.worker_view_until, 0);
}

fn advancing_village(wood: u32, barracks: Option<Building>) -> FakeWorld {
    let (units, mut buildings) = base(21);
    buildings[0] = Building {
        researching: Some(Tech::FeudalAge),
        queued_technologies: vec![Tech::FeudalAge],
        idle: false,
        ..buildings[0].clone()
    };
    buildings.push(building(901, BuildingKind::Mill, (50, 50)));
    buildings.push(building(902, BuildingKind::LumberCamp, (50, 50)));
    buildings.extend(barracks);
    let mut world = FakeWorld::new(units, buildings);
    world.nodes = vec![node(800, ResourceKind::Wood, (55, 48))];
    world.economy = Some(with_age(
        eco(100, wood, 100, 22, 50),
        aoe_sdk::Age::Dark,
        &[Tech::Loom],
    ));
    world
}

#[test]
fn test_farms_cannot_spend_the_first_barracks_budget_while_feudal_researches() {
    for wood in [100, 200, 225] {
        let (_, seat) = play_fresh(&advancing_village(wood, None));
        let kinds = built_kinds(&seat);
        assert!(!kinds.contains(&BuildingKind::Farm), "{:?}", seat.orders);
        assert_eq!(
            kinds.contains(&BuildingKind::Barracks),
            wood == 225,
            "{:?}",
            seat.orders
        );
        assert!(
            !gathers(&seat).is_empty(),
            "workers without affordable food should cut wood"
        );
    }
}

#[test]
fn test_first_barracks_budget_accumulates_before_the_age_is_clicked() {
    let mut world = advancing_village(100, None);
    world.buildings[0] = Building {
        researching: None,
        queued_technologies: Vec::new(),
        idle: true,
        ..world.buildings[0].clone()
    };
    let (_, seat) = play_fresh(&world);
    assert!(!built_kinds(&seat).contains(&BuildingKind::Farm));
    assert!(!gathers(&seat).is_empty());
}

#[test]
fn test_paid_barracks_foundation_or_plan_does_not_keep_reserving_its_wood() {
    for planned in [false, true] {
        let mut brain = Brain::new(Config::default());
        let foundation = Building {
            complete: false,
            ..building(903, BuildingKind::Barracks, (60, 50))
        };
        let world = advancing_village(110, (!planned).then_some(foundation));
        if planned {
            brain.board.plans.push(Plan {
                kind: BuildingKind::Barracks,
                tile: (60, 60),
                tick: world.tick,
            });
        }
        let seat = super::play(&world, &mut brain, &[]);
        let kinds = built_kinds(&seat);
        assert!(kinds.contains(&BuildingKind::Farm), "planned {planned}");
        assert!(
            !kinds.contains(&BuildingKind::Barracks),
            "planned {planned}"
        );
    }
}

#[test]
fn test_surplus_wood_can_fund_a_farm_after_the_first_barracks_is_ordered() {
    let (_, seat) = play_fresh(&advancing_village(285, None));
    let kinds = built_kinds(&seat);
    assert_eq!(
        kinds[..2],
        [BuildingKind::Barracks, BuildingKind::Farm],
        "{:?}",
        seat.orders
    );
}

#[test]
fn a_stalled_foundation_is_restaffed_only_after_visible_blockers_leave() {
    use crate::blackboard::Blackboard;
    use crate::tests::fake::{enemy, with_context};
    use aoe_sdk::{EntityId, Order, UnitKind};

    let (units, mut buildings) = base(3);
    buildings.push(Building {
        complete: false,
        progress: 0,
        ..building(901, BuildingKind::House, (57, 50))
    });
    let mut world = FakeWorld::new(units, buildings);
    world.tick = 1_000;
    world.enemies.push(enemy(902, UnitKind::Militia, (58, 50)));
    let mut board = Blackboard::default();
    board.progress.insert(901, (0, 0));
    let decide = |world: &FakeWorld, board: &mut Blackboard| {
        let (result, seat) = with_context(world, &[], board, &Config::default(), |ctx| {
            crate::play::constructor::step(ctx)
        });
        result.unwrap();
        seat.orders.iter().any(|order| {
            matches!(
                order,
                Order::Construct {
                    building: EntityId(901),
                    ..
                }
            )
        })
    };
    assert!(!decide(&world, &mut board));
    world.enemies[0].x += 2;
    assert!(decide(&world, &mut board));
}
