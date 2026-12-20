//! #1524 W3: every Town Center's office runs the economy and the AI only sets its intents. The
//! AI gives no villager an economy order, walks a villager no domain covers to a Town Center
//! along a proved route, and turns villager training off at the build order's target.
use std::collections::BTreeSet;

use aoe_sdk::{Age, BuildingKind, Order, ResourceKind, Tech, UnitKind};

use super::{castle_base, castle_stock, world_of};
use crate::brain::Brain;
use crate::config::Config;
use crate::tests::fake::{FakeWorld, Recorder, building, node, unit};
use crate::tests::play::play;
use crate::tests::play::{eco, with_age};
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

#[test]
fn test_a_villager_far_from_every_domain_walks_to_a_town_center_once_a_minute() {
    let mut world = governed(8, 8);
    world.units.push(unit(40, (400, 400)));
    let mut brain = Brain::new(Config::default());
    world.tick = 100;
    let seat = play(&world, &mut brain, &[]);
    let walks: Vec<_> = seat
        .orders
        .iter()
        .filter_map(|o| match o {
            Order::Move { unit, to } if unit.0 == 40 => Some((to.x, to.y)),
            _ => None,
        })
        .collect();
    assert_eq!(walks.len(), 1, "{:?}", seat.orders);
    assert!((walks[0].0 - 50).abs() <= 6 && (walks[0].1 - 50).abs() <= 6);
    world.tick = 100 + 10 * 20;
    let seat = play(&world, &mut brain, &[]);
    assert!(!ordered(&seat).contains(&40), "{:?}", seat.orders);
}

#[test]
fn test_a_villager_no_town_center_reaches_is_proved_once_and_left_alone() {
    let mut world = governed(8, 8);
    world.units.push(unit(40, (400, 400)));
    world.route_fn = Some(Box::new(|from: (i32, i32), to: (i32, i32)| {
        let island = |t: (i32, i32)| t.0 >= 300;
        (island(from) == island(to)).then(|| vec![from, to])
    }));
    let mut brain = Brain::new(Config::default());
    for seconds in [0, 10, 70, 130] {
        world.tick = 100 + seconds * 20;
        let seat = play(&world, &mut brain, &[]);
        assert!(
            !ordered(&seat).contains(&40),
            "{seconds} s: {:?}",
            seat.orders
        );
    }
    assert_eq!(
        brain.board.stats.get("walk_unreachable"),
        Some(&1),
        "proved once"
    );
}

#[test]
fn test_the_ai_builds_no_house_at_the_population_cap() {
    let mut world = governed(12, 12);
    world.economy = Some(Economy {
        population: 150,
        ..rich()
    });
    let mut brain = Brain::new(Config::default());
    let seat = play(&world, &mut brain, &[]);
    let houses = seat
        .orders
        .iter()
        .filter(|o| {
            matches!(
                o,
                Order::Build {
                    kind: BuildingKind::House,
                    ..
                }
            )
        })
        .count();
    assert_eq!(houses, 0, "{:?}", seat.orders);
}

#[test]
fn test_villager_training_is_an_intent_off_at_the_target() {
    let settings = |world: &FakeWorld| {
        let mut brain = Brain::new(Config::default());
        let seat = play(world, &mut brain, &[]);
        seat.orders
            .iter()
            .find_map(|o| match o {
                Order::StewardSettings { training, .. } => Some(*training),
                _ => None,
            })
            .expect("the office gets its intents")
    };
    assert!(settings(&governed(12, 12)), "twelve villagers: train more");
    let config = Config::default();
    let full = config.base_villagers.max(config.workers_per_center);
    // The realm wants a second Town Center at thirty villagers and has only
    // one: a full complement of villagers for it trains ahead, so the plateau
    // at one center's head count does not hold the economy back until the
    // second center stands.
    assert!(
        settings(&governed(full, full)),
        "a center's worth, a second wanted: keep training"
    );
    let ahead = full + config.workers_per_center;
    assert!(
        !settings(&governed(ahead, ahead)),
        "the next center's worth too: stop"
    );
}

/// #2290: past the Town Centers' complement the offices keep training while the
/// villagers have work, however large the army, and stop once one in twenty idles.
#[test]
fn test_villager_training_continues_past_the_complement_while_employed() {
    let training = |idle: u32| {
        let config = Config::default();
        let villagers = config.workers_per_center * 3;
        let mut world = governed(villagers, villagers);
        // No age left to save for, and a large army on top of the villagers.
        world.economy.as_mut().unwrap().age = Age::Imperial;
        world.units.extend(
            (0..400).map(|i| crate::tests::fake::unit_of(5000 + i, UnitKind::Halberdier, (60, 60))),
        );
        for v in world
            .units
            .iter_mut()
            .filter(|u| u.kind == UnitKind::Villager)
            .skip(idle as usize)
        {
            v.idle = false;
        }
        let mut brain = Brain::new(config);
        let seat = play(&world, &mut brain, &[]);
        seat.orders
            .iter()
            .find_map(|o| match o {
                Order::StewardSettings { training, .. } => Some(*training),
                _ => None,
            })
            .expect("the office gets its intents")
    };
    assert!(training(0), "all employed: keep training");
    assert!(training(9), "under one in twenty idle: keep training");
    assert!(!training(60), "a third idle: no more villagers");
}

/// #2413: the offices train a villager with every 50 food they see, so once everything for the
/// Feudal Age stands the town stops them and saves, however far the food is from the price; with
/// a building kind missing, villagers keep training.
#[test]
fn test_the_town_saves_for_the_feudal_age_as_soon_as_everything_stands() {
    let training = |food: u32, villagers: u32| {
        let mut world = governed(villagers, villagers);
        world
            .buildings
            .push(building(700, BuildingKind::Mill, (54, 50)));
        world
            .buildings
            .push(building(701, BuildingKind::LumberCamp, (58, 50)));
        world.economy = Some(with_age(
            eco(food, 200, 0, 23, 30),
            Age::Dark,
            &[Tech::Loom],
        ));
        let mut brain = Brain::new(Config::default());
        let seat = play(&world, &mut brain, &[]);
        seat.orders
            .iter()
            .find_map(|o| match o {
                Order::StewardSettings { training, .. } => Some(*training),
                _ => None,
            })
            .expect("the office gets its intents")
    };
    assert!(
        training(100, 12),
        "too few villagers for the age: keep training"
    );
    assert!(
        !training(100, 22),
        "everything stands: save, far from the price"
    );
    assert!(!training(400, 22), "and near it");
}

#[test]
fn test_settings_are_not_resent_for_a_small_drift() {
    let mut world = governed(40, 40);
    let mut brain = Brain::new(Config::default());
    let mut sent = 0;
    for step in 0..12_u64 {
        world.tick = 100 + step * 40;
        for v in world
            .units
            .iter_mut()
            .filter(|u| u.kind == UnitKind::Villager)
        {
            v.idle = false;
            v.task = aoe_sdk::UnitTask::Gathering;
            v.gathering = Some(if (u64::from(v.id) + step) % 3 == 0 {
                ResourceKind::Wood
            } else {
                ResourceKind::Food
            });
        }
        let seat = play(&world, &mut brain, &[]);
        sent += seat
            .orders
            .iter()
            .filter(|o| matches!(o, Order::StewardSettings { .. }))
            .count();
    }
    assert!(sent <= 2, "settings sent {sent} times");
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

#[test]
fn test_no_steward_is_trained_before_the_castle_age() {
    let (units, mut buildings) = castle_base(30, 0);
    buildings[0].garrison.clear();
    buildings[0].steward = None;
    let mut world = world_of(units, buildings, rich());
    world.economy = Some(with_age(
        eco(3000, 900, 3000, 70, 150),
        Age::Feudal,
        &[Tech::Loom],
    ));
    let mut brain = Brain::new(Config::default());
    let seat = play(&world, &mut brain, &[]);
    assert!(!seat.orders.iter().any(|o| matches!(
        o,
        Order::Train {
            kind: UnitKind::Steward,
            ..
        }
    )));
}
