//! #1524 W3 slice 1: Stewards run the economy and the AI sets their intents.
//! A villager a Steward manages gets no economy order from the AI, an
//! unmanaged one waits for a Steward that has room, and the AI builds no
//! houses while Stewards govern.
use std::collections::BTreeSet;

use aoe_sdk::{BuildingKind, Order, ResourceKind, UnitKind};

use super::{castle_base, castle_stock, world_of};
use crate::blackboard::Blackboard;
use crate::brain::Brain;
use crate::config::Config;
use crate::context::Context;
use crate::play::buildorder::wanted_centers;
use crate::play::economy::steward_builds;
use crate::tests::fake::{FakeWorld, Recorder, node, unit};
use crate::tests::play::play;
use crate::view::{Economy, StewardOffice};

const STEWARD: u32 = 900;

fn rich() -> Economy {
    castle_stock((3000, 900, 3000, 900), 70, 150)
}

/// A Castle Age realm whose Town Center (500) seats a Steward, with wood
/// and food beside it.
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
        node(3, ResourceKind::Gold, (44, 60)),
    ];
    world
}

/// Units given an economy order: gather, farm, move, or build a house, farm
/// or camp (a Castle is still the AI's to build).
fn ordered(seat: &Recorder) -> BTreeSet<u32> {
    seat.orders
        .iter()
        .flat_map(|o| match o {
            Order::Gather { unit, .. } | Order::Farm { unit, .. } | Order::Move { unit, .. } => {
                vec![unit.0]
            }
            Order::Build { builders, kind, .. } if steward_builds(*kind) => {
                builders.iter().map(|b| b.0).collect()
            }
            _ => Vec::new(),
        })
        .collect()
}

#[test]
fn test_idle_villagers_a_steward_manages_get_no_ai_order_however_long_they_wait() {
    let mut world = governed(12, 12);
    let mut brain = Brain::new(Config::default());
    for seconds in [0, 10, 30, 90] {
        world.tick = 100 + seconds * 20;
        let seat = play(&world, &mut brain, &[]);
        let villagers: BTreeSet<u32> = (1..=12).collect();
        assert!(
            ordered(&seat).is_disjoint(&villagers),
            "{seconds} s: {:?}",
            seat.orders
        );
    }
}

#[test]
fn test_an_unmanaged_villager_in_a_domain_waits_for_its_steward_then_gets_a_job() {
    // Villagers 1-11 are managed; 12 is not, idle beside the Town Center.
    let mut world = governed(12, 11);
    let mut brain = Brain::new(Config::default());
    world.tick = 100;
    let seat = play(&world, &mut brain, &[]);
    assert!(!ordered(&seat).contains(&12), "{:?}", seat.orders);
    world.tick = 100 + 10 * 20;
    let seat = play(&world, &mut brain, &[]);
    assert!(!ordered(&seat).contains(&12), "{:?}", seat.orders);
    // Not adopted after the wait: ground the domain does not reach.
    world.tick = 100 + 25 * 20;
    let seat = play(&world, &mut brain, &[]);
    assert!(ordered(&seat).contains(&12), "{:?}", seat.orders);
}

#[test]
fn test_an_unmanaged_villager_far_from_every_domain_walks_to_a_steward_with_room() {
    let mut world = governed(8, 7);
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
    let (x, y) = walks[0];
    assert!((x - 50).abs() <= 6 && (y - 50).abs() <= 6, "{walks:?}");
    // One walk a minute, not one per decision.
    world.tick = 100 + 10 * 20;
    let seat = play(&world, &mut brain, &[]);
    assert!(!ordered(&seat).contains(&40), "{:?}", seat.orders);
}

#[test]
fn test_a_full_steward_leaves_the_overflow_to_the_ai() {
    let config = Config {
        steward_cap: 4,
        ..Config::default()
    };
    let mut world = governed(8, 4);
    let mut brain = Brain::new(config);
    world.tick = 100;
    let seat = play(&world, &mut brain, &[]);
    let overflow: BTreeSet<u32> = (5..=8).collect();
    assert!(!ordered(&seat).is_disjoint(&overflow), "{:?}", seat.orders);
}

#[test]
fn test_stewards_build_the_houses_once_they_govern() {
    let mut world = governed(12, 12);
    world.economy = Some(Economy {
        population: 148,
        ..rich()
    });
    let mut brain = Brain::new(Config::default());
    world.tick = 100;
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
fn test_steward_settings_are_not_resent_for_a_small_drift() {
    let mut world = governed(40, 40);
    let mut brain = Brain::new(Config::default());
    let mut sent = 0;
    for step in 0..12_u64 {
        world.tick = 100 + step * 40;
        // A few villagers change resource each decision.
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

#[test]
fn test_a_steward_that_trains_fills_its_own_town_center_queue() {
    let world = governed(12, 12);
    let mut brain = Brain::new(Config::default());
    let seat = play(&world, &mut brain, &[]);
    let villagers_at_500 = seat
        .orders
        .iter()
        .filter(|o| {
            matches!(o, Order::Train { building, kind: UnitKind::Villager } if building.0 == 500)
        })
        .count();
    assert_eq!(villagers_at_500, 0, "{:?}", seat.orders);
}

#[test]
fn test_full_domains_ask_for_another_town_center() {
    let wanted = |world: &FakeWorld| {
        let (mut board, config, mut seat) = (
            Blackboard::default(),
            Config::default(),
            Recorder::default(),
        );
        let ctx = Context::new(world, &[], &mut board, &config, &mut seat);
        wanted_centers(&ctx)
    };
    let mut world = governed(12, 12);
    assert_eq!(wanted(&world), 1, "twelve villagers, room to spare");
    if let Some(office) = world.buildings[0].steward.as_mut() {
        office.full = true;
    }
    assert_eq!(wanted(&world), 2, "its one domain reports full");
}

#[test]
fn test_a_villager_no_town_center_can_reach_is_not_walked_but_left_to_the_ai() {
    let mut world = governed(8, 7);
    world.units.push(unit(40, (400, 400)));
    // An island: nothing reaches the villager's tile from home, or back.
    world.route_fn = Some(Box::new(|from: (i32, i32), to: (i32, i32)| {
        let island = |t: (i32, i32)| t.0 >= 300;
        (island(from) == island(to)).then(|| vec![from, to])
    }));
    let mut brain = Brain::new(Config::default());
    world.tick = 100;
    let seat = play(&world, &mut brain, &[]);
    let walked = seat
        .orders
        .iter()
        .any(|o| matches!(o, Order::Move { unit, to } if unit.0 == 40 && to.x < 300));
    assert!(!walked, "{:?}", seat.orders);
    assert_eq!(brain.board.stats.get("walk_unreachable"), Some(&1));
    // From then on the AI, not a Steward, finds it something to do.
    world.tick = 100 + 5 * 20;
    let _ = play(&world, &mut brain, &[]);
    assert_eq!(
        brain.board.stats.get("walk_unreachable"),
        Some(&1),
        "proved once"
    );
}
