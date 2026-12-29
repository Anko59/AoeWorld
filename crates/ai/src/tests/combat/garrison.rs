//! Who is sent when raiders come near a town while another one is raided.
use aoe_sdk::{EntityId, Order, UnitKind};

use super::{raider, step};
use crate::blackboard::Blackboard;
use crate::config::Config;
use crate::tests::fake::{FakeWorld, base};

/// The brain of a loaded game starts empty: it takes over who is inside, once.
#[test]
fn a_loaded_realm_lets_out_the_villagers_it_had_sheltered() {
    let (units, mut buildings) = base(1);
    let (center, inside) = (buildings[0].id, 77);
    buildings[0].garrison_capacity = 15;
    buildings[0].garrison = vec![
        (inside, UnitKind::Villager, 20, 25),
        (90, UnitKind::Steward, 50, 50),
        (91, UnitKind::King, 75, 75),
    ];
    let mut world = FakeWorld::new(units, buildings);
    let mut board = Blackboard::default();
    let cfg = Config::default();
    let out = |unit| Order::Ungarrison {
        building: EntityId(center),
        unit: Some(EntityId(unit)),
    };
    world.enemies = vec![raider(800, (55, 53))];
    let threatened = step(&world, &[], &mut board, &cfg).orders;
    assert!(!threatened.contains(&out(inside)));
    world.enemies.clear();
    world.tick += 20 * 9;
    let calm = step(&world, &[], &mut board, &cfg).orders;
    assert!(calm.contains(&out(inside)));
    assert!(!calm.contains(&out(90)));
    assert!(!calm.contains(&out(91)));
    assert!(!calm.iter().any(|order| matches!(order,
        Order::Delete { entities } if entities.contains(&EntityId(center))
    )));
    // Later on an office of the game shelters its own villagers, and lets them out itself.
    world.buildings[0].garrison = vec![(78, UnitKind::Villager, 20, 25)];
    world.tick += 20 * 60;
    assert!(
        !step(&world, &[], &mut board, &cfg)
            .orders
            .contains(&out(78))
    );
}
