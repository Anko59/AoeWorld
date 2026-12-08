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
