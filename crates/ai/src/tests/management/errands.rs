//! A villager walking to a build site keeps it until he arrives, gets other
//! work, or has had a minute (#2670).
use aoe_sdk::{BuildingKind, CommandResult, EntityId, Order, ResourceKind, TileCoord, UnitTask};

use super::{Kingdom, Sent, kingdom, scene, world_of};
use crate::brain;
use crate::play::constructor;
use crate::play::management::ManagementManager;
use crate::tests::fake::{building, economy, order_result, unit, with_task};
use crate::view::{Building, Economy, Tile, Unit};

fn walking(id: u32, tile: Tile) -> Unit {
    Unit {
        moving: true,
        ..with_task(unit(id, tile), UnitTask::Moving)
    }
}

fn foundation(id: u32, tile: Tile) -> Building {
    Building {
        complete: false,
        progress: 0,
        ..building(id, BuildingKind::Barracks, tile)
    }
}

/// Villager 1 walking, villager 2 idle farther off, and stalled foundations.
/// No wood: nothing new is placed, only foundations are staffed.
fn stalled(sites: &[(u32, Tile)]) -> Kingdom {
    let mut buildings = vec![building(500, BuildingKind::TownCenter, (50, 50))];
    buildings.extend(sites.iter().map(|&(id, tile)| foundation(id, tile)));
    let poor = Economy {
        wood: 0,
        ..economy()
    };
    let units = vec![walking(1, (79, 49)), unit(2, (60, 50))];
    let mut realm = scene(world_of(units, buildings, poor));
    for &(id, _) in sites {
        realm.board.progress.insert(id, (0, 0));
    }
    realm.world.tick = 1_000;
    realm
}

fn send(realm: &mut Kingdom, site: u32) {
    let order = Order::Construct {
        builders: vec![EntityId(1)],
        building: EntityId(site),
    };
    realm.ctx().order("construct", order).expect("an order");
}

fn after(realm: &mut Kingdom, seconds: u64) {
    realm.world.tick += realm.ticks(seconds);
}

/// (builders, building) of every Construct order after the first one.
fn restaffed(realm: &Kingdom) -> Vec<(Vec<u32>, u32)> {
    realm
        .tape()
        .orders()
        .iter()
        .skip(1)
        .filter_map(|order| match order {
            Order::Construct { builders, building } => {
                Some((builders.iter().map(|b| b.0).collect(), building.0))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_walking_builder_is_not_taken_for_a_second_site() {
    let mut realm = stalled(&[(700, (100, 50)), (701, (80, 50))]);
    send(&mut realm, 700);
    after(&mut realm, 10);
    constructor::step(&mut realm.ctx()).unwrap();
    // Site 700 is left to him; 701 gets the idle man, though farther from it.
    assert_eq!(restaffed(&realm), vec![(vec![2], 701)]);
}

#[test]
fn a_free_villager_is_chosen_over_a_nearer_walking_builder() {
    let mut realm = stalled(&[(700, (100, 50))]);
    send(&mut realm, 700);
    let ctx = realm.ctx();
    let chosen = constructor::builder_near(&ctx, (79, 49)).map(|v| v.id);
    assert_eq!(chosen, Some(2));
}

#[test]
fn a_new_town_center_leaves_walking_builders_alone() {
    let mut realm = kingdom(180, 1);
    realm.push_building(foundation(700, (400, 400)));
    let order = Order::Construct {
        builders: (5..=180).map(EntityId).collect(),
        building: EntityId(700),
    };
    realm.ctx().order("construct", order).expect("an order");
    ManagementManager::default()
        .expand(&mut realm.ctx())
        .unwrap();
    let orders = realm.tape().orders();
    assert_eq!(orders.builds().len(), 1);
    let mut crew: Vec<u32> = orders
        .iter()
        .filter_map(|order| match order {
            Order::Build { builders, .. } => Some(builders),
            _ => None,
        })
        .flatten()
        .map(|b| b.0)
        .collect();
    crew.sort_unstable();
    assert_eq!(crew, vec![1, 2, 3, 4]);
}

#[test]
fn a_builder_who_never_arrives_gives_up_his_site_after_a_minute() {
    let mut realm = stalled(&[(700, (80, 50))]);
    send(&mut realm, 700);
    after(&mut realm, 50);
    constructor::step(&mut realm.ctx()).unwrap();
    assert!(restaffed(&realm).is_empty());
    after(&mut realm, 11);
    constructor::step(&mut realm.ctx()).unwrap();
    // He is still the nearer one, but the other goes first.
    assert_eq!(restaffed(&realm), vec![(vec![2], 700)]);
    assert!(!realm.board.builders.contains_key(&1));
}

/// The game sends a builder who cannot reach his site on to another one
/// without an order. The first must not wait for him while he builds there.
#[test]
fn a_builder_working_elsewhere_does_not_hold_his_first_site() {
    for task in [UnitTask::Building, UnitTask::Seeding] {
        let mut realm = stalled(&[(700, (100, 50))]);
        send(&mut realm, 700);
        after(&mut realm, 10);
        realm.world.units[0] = with_task(unit(1, (60, 80)), task);
        constructor::step(&mut realm.ctx()).unwrap();
        assert_eq!(restaffed(&realm), vec![(vec![2], 700)]);
        assert!(!realm.board.builders.contains_key(&1));
    }
}

#[test]
fn a_refused_order_frees_the_builder_at_once() {
    let mut realm = stalled(&[(700, (100, 50))]);
    send(&mut realm, 700);
    assert!(realm.board.builders.contains_key(&1));
    let events = [order_result(1, CommandResult::RejectedUnreachable)];
    brain::absorb(&mut realm.ctx_with(&events));
    assert!(!realm.board.builders.contains_key(&1));
}

#[test]
fn a_finished_site_or_another_job_frees_the_builder() {
    let ends: [fn(&mut Kingdom); 4] = [
        |realm| realm.world.buildings[1].complete = true,
        |realm| {
            realm.world.buildings.remove(1);
        },
        |realm| realm.world.units[0].gathering = Some(ResourceKind::Wood),
        |realm| realm.world.units[0] = unit(1, (79, 49)),
    ];
    for end in ends {
        let mut realm = stalled(&[(700, (100, 50))]);
        send(&mut realm, 700);
        after(&mut realm, 3);
        constructor::refresh(&mut realm.ctx());
        assert!(realm.board.builders.contains_key(&1));
        end(&mut realm);
        constructor::refresh(&mut realm.ctx());
        assert!(!realm.board.builders.contains_key(&1));
    }
    // An order for something else ends the errand without waiting.
    let mut realm = stalled(&[(700, (100, 50))]);
    send(&mut realm, 700);
    assert!(realm.board.builders.contains_key(&1));
    let order = Order::Move {
        unit: EntityId(1),
        to: TileCoord::new(40, 40),
    };
    realm.ctx().order("move", order).expect("an order");
    assert!(!realm.board.builders.contains_key(&1));
}
