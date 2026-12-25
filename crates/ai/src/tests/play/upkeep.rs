use super::*;
use crate::blackboard::Blackboard;
use crate::tests::fake::{FakeWorld, base, building, with_context};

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

/// 70 wood a minute is the work of five woodcutters.
#[test]
fn a_wood_bill_puts_the_villagers_that_pay_it_on_wood() {
    let (units, buildings) = base(50);
    let shares = |wood_upkeep_per_minute| {
        let mut world = FakeWorld::new(units.clone(), buildings.clone());
        let castle = with_age(eco(900, 900, 500, 51, 140), Age::Castle, &[Tech::Loom]);
        world.economy = Some(Economy {
            wood_upkeep_per_minute,
            ..castle
        });
        with_context(
            &world,
            &[],
            &mut Blackboard::default(),
            &Config::default(),
            |ctx| crate::play::economy::shares(ctx),
        )
        .0
    };
    let (free, billed) = (shares(0), shares(70));
    // Food, wood, gold, stone.
    assert!(
        (billed[1] - free[1] - 0.1).abs() < 0.001,
        "{free:?} {billed:?}"
    );
    let sum = |shares: [f64; 4]| shares.iter().sum::<f64>();
    assert!((sum(billed) - sum(free)).abs() < 1e-9);
    // The others give in proportion, so none of them is emptied for it.
    for other in [0, 2] {
        assert!(billed[other] > 0.8 * free[other], "{free:?} {billed:?}");
    }
    // A bill beyond any realm's means leaves the other work standing.
    let ruinous = shares(100_000);
    assert!((ruinous[1] - free[1] - 0.25).abs() < 0.001, "{ruinous:?}");
}

/// Whatever takes wood leaves a minute of the bill in stock, so an old realm
/// does not spend its buildings down to half speed.
#[test]
fn a_wood_bill_is_kept_before_wood_is_spent() {
    let (units, buildings) = base(50);
    let checks = |wood, wood_upkeep_per_minute, buildings: &[_]| {
        let mut world = FakeWorld::new(units.clone(), buildings.to_vec());
        let castle = with_age(eco(900, wood, 500, 51, 140), Age::Castle, &[Tech::Loom]);
        world.economy = Some(Economy {
            wood_upkeep_per_minute,
            ..castle
        });
        let mut board = Blackboard::default();
        let config = Config::default();
        with_context(&world, &[], &mut board, &config, |ctx| {
            [
                ctx.can_afford([60, 25, 0, 0]),
                ctx.can_afford([60, 0, 20, 0]),
                ctx.can_afford_building(BuildingKind::House),
                ctx.can_afford_building(BuildingKind::LumberCamp),
                ctx.market_wood_reserve() == config.market_wood_reserve + wood_upkeep_per_minute,
            ]
        })
        .0
    };
    assert_eq!(checks(100, 0, &buildings), [true; 5]);
    // A soldier without wood and the camp that pays the bill do not wait.
    let waits = [false, true, false, true, true];
    assert_eq!(checks(100, 76, &buildings), waits);
    assert_eq!(checks(101, 76, &buildings), [true; 5]);
    // Without a Town Center its buildings come first.
    assert_eq!(checks(100, 76, &[]), [false, true, true, true, true]);
}
