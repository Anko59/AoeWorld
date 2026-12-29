//! A villager walking to a build site keeps it until he arrives, gets other
//! work, or has had a minute (#2670).
use aoe_sdk::{BuildingKind, EntityId, Order, UnitTask};

use super::{Kingdom, scene, world_of};

use crate::play::constructor;

use crate::tests::fake::{building, economy, unit, with_task};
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
