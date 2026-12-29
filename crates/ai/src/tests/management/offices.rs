//! #1524 W3: every Town Center's office runs the economy and the AI only sets its intents. The
//! AI gives no villager an economy order, walks a villager no domain covers to a Town Center
//! along a proved route, and turns villager training off at the build order's target.
use std::collections::BTreeSet;

use aoe_sdk::{BuildingKind, Order, ResourceKind, UnitKind};

use super::{castle_base, castle_stock, world_of};
use crate::brain::Brain;
use crate::config::Config;
use crate::tests::fake::{FakeWorld, Recorder, building, node};
use crate::tests::play::play;

use crate::view::{Economy, StewardOffice};

const STEWARD: u32 = 900;

fn rich() -> Economy {
    castle_stock((3000, 900, 3000, 900), 70, 150)
}

/// A realm whose Town Center (500) holds its office, `managed` of its villagers adopted.
fn governed(villagers: u32, managed: u32) -> FakeWorld {
    let (mut units, mut buildings) = castle_base(villagers, 0);
    for v in units.iter_mut().filter(|u| u.kind == UnitKind::Villager) {
        if v.id <= managed {
            v.managed_by = Some(STEWARD);
        }
    }
    units.retain(|u| u.kind != UnitKind::Scout);
    buildings[0].garrison = vec![(STEWARD, UnitKind::Steward, 50, 50)];
    buildings[0].steward = Some(StewardOffice {
        id: STEWARD,
        cap: 100,
        training: true,
        managed: managed as u16,
        residents: villagers as u16,
        full: false,
    });
    let mut world = world_of(units, buildings, rich());
    world.nodes = vec![
        node(1, ResourceKind::Wood, (56, 52)),
        node(2, ResourceKind::Food, (44, 52)),
    ];
    world
}

/// Units given an economy order: gather, farm, move, or build a house, farm or camp.
fn ordered(seat: &Recorder) -> BTreeSet<u32> {
    seat.orders
        .iter()
        .flat_map(|o| match o {
            Order::Gather { unit, .. } | Order::Farm { unit, .. } | Order::Move { unit, .. } => {
                vec![unit.0]
            }
            Order::Build { builders, kind, .. } if crate::play::economy::steward_builds(*kind) => {
                builders.iter().map(|b| b.0).collect()
            }
            _ => Vec::new(),
        })
        .collect()
}

#[test]
fn test_no_villager_gets_an_economy_order_managed_or_not() {
    // Twelve villagers, four of them not yet adopted, all idle inside the domain.
    let mut world = governed(12, 8);
    let mut brain = Brain::new(Config::default());
    for seconds in [0, 10, 30, 90] {
        world.tick = 100 + seconds * 20;
        let seat = play(&world, &mut brain, &[]);
        assert!(ordered(&seat).is_empty(), "{seconds} s: {:?}", seat.orders);
        let villagers = seat
            .orders
            .iter()
            .filter(|o| {
                matches!(
                    o,
                    Order::Train {
                        kind: UnitKind::Villager,
                        ..
                    }
                )
            })
            .count();
        assert_eq!(villagers, 0, "the office trains villagers");
    }
}

/// #1976: no Town Center is handed a Steward; the realm queues and pays for one in each, and
/// every Town Center has one within a bounded number of decisions (here 20 s apart).
#[test]
fn test_every_town_center_gets_a_paid_steward_within_a_few_decisions() {
    let (units, mut buildings) = castle_base(30, 0);
    buildings[0].garrison.clear();
    buildings[0].steward = None;
    buildings.push(building(510, BuildingKind::TownCenter, (150, 60)));
    buildings.push(building(511, BuildingKind::TownCenter, (60, 150)));
    let mut brain = Brain::new(Config::default());
    let mut queued: BTreeSet<u32> = BTreeSet::new();
    for step in 0..6_u64 {
        let mut world = world_of(units.clone(), buildings.clone(), rich());
        world.tick = 100 + step * 400;
        let seat = play(&world, &mut brain, &[]);
        for order in &seat.orders {
            if let Order::Train {
                building,
                kind: UnitKind::Steward,
            } = order
            {
                assert!(queued.insert(building.0), "{} queued twice", building.0);
                let b = buildings.iter_mut().find(|b| b.id == building.0).unwrap();
                b.queued_units = vec![UnitKind::Steward];
                b.queue_length = 1;
            }
        }
    }
    assert_eq!(queued, BTreeSet::from([500, 510, 511]));
}
