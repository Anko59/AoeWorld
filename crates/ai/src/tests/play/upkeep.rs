use super::*;
use crate::blackboard::Blackboard;
use crate::tests::fake::{FakeWorld, base, building, with_context};

#[test]
fn food_reserve_limits_military_recruitment_without_stopping_villagers() {
    let (units, mut buildings) = base(20);
    buildings.push(building(600, BuildingKind::Barracks, (60, 50)));
    let ready = with_age(eco(180, 900, 500, 21, 40), Age::Feudal, &[Tech::Loom]);
    let mut world = FakeWorld::new(units, buildings);
    for (upkeep, recruits) in [(0, true), (180, false)] {
        world.economy = Some(Economy {
            food_upkeep_per_minute: upkeep,
            ..ready.clone()
        });
        let (_, orders) = with_context(
            &world,
            &[],
            &mut Blackboard::default(),
            &Config::default(),
            |ctx| {
                crate::play::economy::produce(ctx).unwrap();
                crate::play::military::train(ctx).unwrap();
            },
        );
        let trained = trains(&orders);
        assert!(trained.contains(&(500, UnitKind::Villager)));
        assert_eq!(trained.iter().any(|(id, _)| *id == 600), recruits);
    }
}

#[test]
fn supplying_a_large_army_sends_an_extra_worker_to_a_farm() {
    use crate::tests::fake::node;
    use aoe_sdk::{ResourceKind, UnitTask};

    let (mut units, mut buildings) = base(10);
    for worker in units.iter_mut().take(6) {
        worker.task = UnitTask::Farming;
        worker.idle = false;
    }
    for worker in units.iter_mut().skip(6).take(3) {
        worker.task = UnitTask::Gathering;
        worker.idle = false;
        worker.gathering = Some(ResourceKind::Wood);
    }
    buildings.push(building(600, BuildingKind::Mill, (54, 50)));
    buildings.push(building(700, BuildingKind::Farm, (56, 50)));
    let mut world = FakeWorld::new(units, buildings);
    let ready = eco(200, 300, 100, 11, 30);
    world.economy = Some(ready.clone());
    world.nodes = vec![node(1, ResourceKind::Wood, (55, 53))];
    world.tick = 400;
    let (_, baseline) = play_fresh(&world);
    assert!(farms(&baseline).is_empty());

    world.economy = Some(Economy {
        food_upkeep_per_minute: 140,
        ..ready
    });
    let (_, supplied) = play_fresh(&world);
    assert_eq!(farms(&supplied), vec![(10, 700)]);
}

#[test]
fn a_large_idle_reserve_delays_recruitment_during_peacetime() {
    use crate::tests::fake::unit_of;
    use aoe_sdk::UnitTask;

    let (mut units, mut buildings) = base(20);
    buildings.push(building(600, BuildingKind::Barracks, (60, 50)));
    units.extend((0..100).map(|i| unit_of(200 + i, UnitKind::Militia, (55, 55))));
    let ready = with_age(eco(180, 900, 500, 121, 140), Age::Feudal, &[Tech::Loom]);
    let ready = Economy {
        food_upkeep_per_minute: 101,
        ..ready
    };
    let mut marching = units.clone();
    for soldier in &mut marching[21..] {
        soldier.task = UnitTask::Moving;
        soldier.idle = false;
        soldier.moving = true;
    }
    let recruits = |units| {
        let mut world = FakeWorld::new(units, buildings.clone());
        world.economy = Some(ready.clone());
        let (_, orders) = with_context(
            &world,
            &[],
            &mut Blackboard::default(),
            &Config::default(),
            |ctx| crate::play::military::train(ctx).unwrap(),
        );
        trains(&orders)
    };
    assert!(recruits(marching).iter().any(|(id, _)| *id == 600));
    assert!(!recruits(units).iter().any(|(id, _)| *id == 600));
}

#[test]
fn farmers_sent_in_one_decision_read_the_buildings_from_the_view_once() {
    let (units, mut buildings) = base(6);
    for (id, x) in [(700, 56), (701, 59), (702, 62)] {
        buildings.push(building(id, BuildingKind::Farm, (x, 50)));
    }
    let mut world = FakeWorld::new(units, buildings);
    world.economy = Some(eco(50, 300, 100, 6, 30));
    let (_, orders) = with_context(
        &world,
        &[],
        &mut Blackboard::default(),
        &Config::default(),
        |ctx| {
            crate::play::economy::work(ctx).unwrap();
        },
    );
    assert!(farms(&orders).len() >= 2, "{:?}", orders.orders);
    assert_eq!(world.building_reads.get(), 1);
}

#[test]
fn a_wood_gatherer_far_from_a_dropoff_gets_a_lumber_camp_by_its_tree() {
    use crate::tests::fake::node;
    use aoe_sdk::{ResourceKind, UnitTask};

    let (mut units, buildings) = base(2);
    let lumberjack = &mut units[0];
    (lumberjack.x, lumberjack.y) = (80, 50);
    lumberjack.task = UnitTask::Gathering;
    lumberjack.idle = false;
    lumberjack.gathering = Some(ResourceKind::Wood);
    let mut world = FakeWorld::new(units, buildings);
    world.economy = Some(eco(200, 500, 100, 3, 10));
    world.nodes = vec![
        node(1, ResourceKind::Wood, (81, 50)),
        node(2, ResourceKind::Wood, (52, 60)),
    ];
    let config = Config {
        defer_to_steward: false,
        ..Config::default()
    };
    let (_, orders) = with_context(&world, &[], &mut Blackboard::default(), &config, |ctx| {
        crate::play::economy::wood_dropoff(ctx).unwrap();
    });
    let camps: Vec<_> = builds(&orders)
        .into_iter()
        .filter(|(kind, _)| *kind == BuildingKind::LumberCamp)
        .collect();
    assert_eq!(camps.len(), 1, "{:?}", orders.orders);
    assert!(
        crate::geometry::dist(camps[0].1, (81, 50)) < 9.0,
        "{camps:?}"
    );
}
