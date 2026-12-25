//! Soldiers and jobless villagers shut in between the realm's buildings are
//! let out, one building at a time.
use super::*;
use crate::play::management::ManagementManager;
use aoe_sdk::UnitTask;

const YARD: Tile = (62, 62);
const HOUSE: u32 = 700;
const MILL: u32 = 701;

/// `soldiers` Spearmen on a closed yard, with a House and one of two Mills
/// beside it.
fn shut_in(soldiers: u32) -> Kingdom {
    let (mut units, mut buildings) = castle_base(5, 0);
    units.extend((0..soldiers).map(|i| unit_of(300 + i, UnitKind::Spearman, YARD)));
    buildings.extend([
        building(HOUSE, BuildingKind::House, (63, 62)),
        building(MILL, BuildingKind::Mill, (62, 63)),
        building(702, BuildingKind::Mill, (90, 90)),
    ]);
    let mut world = world_of(units, buildings, castle_economy());
    world.closed = vec![vec![YARD]];
    world.doors = vec![HOUSE, MILL];
    scene(world)
}

/// The buildings pulled down at `seconds` after the first look.
fn pulled_down(realm: &mut Kingdom, seconds: u64) -> Vec<u32> {
    realm.world.tick = 100 + seconds * u64::from(realm.world.tick_hz);
    let before = realm.tape().orders().len();
    ManagementManager::default()
        .open_pockets(&mut realm.ctx())
        .expect("the order budget holds");
    realm.tape().orders()[before..]
        .iter()
        .flat_map(|order| match order {
            Order::Delete { entities } => entities.iter().map(|id| id.0).collect(),
            _ => Vec::new(),
        })
        .collect()
}

#[test]
fn a_realm_opens_a_lasting_pocket_with_its_cheapest_building() {
    let mut realm = shut_in(10);
    assert!(pulled_down(&mut realm, 0).is_empty(), "it may still open");
    assert!(pulled_down(&mut realm, 20).is_empty(), "it may still open");
    assert_eq!(pulled_down(&mut realm, 40), [HOUSE]);
    // The House is gone and the yard still closed: the next look goes on.
    realm.world.buildings.retain(|b| b.id != HOUSE);
    assert!(pulled_down(&mut realm, 50).is_empty(), "one at a time");
    assert_eq!(pulled_down(&mut realm, 60), [MILL]);
}

#[test]
fn a_yard_that_grew_and_stays_closed_keeps_its_turn() {
    let mut realm = shut_in(10);
    assert!(pulled_down(&mut realm, 0).is_empty());
    assert_eq!(pulled_down(&mut realm, 40), [HOUSE]);
    // The place of the House joins the yard, above its old first tile.
    realm.world.buildings.retain(|b| b.id != HOUSE);
    realm.world.closed = vec![vec![(63, 61), YARD, (63, 62)]];
    assert_eq!(pulled_down(&mut realm, 60), [MILL]);
}

#[test]
fn a_pocket_that_opened_meanwhile_costs_nothing() {
    let mut realm = shut_in(10);
    assert!(pulled_down(&mut realm, 0).is_empty());
    let closed = std::mem::take(&mut realm.world.closed);
    assert!(pulled_down(&mut realm, 40).is_empty());
    // Closed again, it waits its time again.
    realm.world.closed = closed;
    assert!(pulled_down(&mut realm, 100).is_empty());
    assert_eq!(pulled_down(&mut realm, 140), [HOUSE]);
}

#[test]
fn a_town_center_a_last_mill_and_a_dear_way_out_stay() {
    let of_kind = |b: &&Building| b.kind == BuildingKind::TownCenter;
    let center = shut_in(10).world.buildings.iter().find(of_kind).unwrap().id;
    // One Spearman costs less than a Mill, ten cost more.
    for (soldiers, door, mills) in [(10, center, 2), (10, MILL, 1), (1, MILL, 2)] {
        let mut realm = shut_in(soldiers);
        if mills == 1 {
            realm.world.buildings.retain(|b| b.id != 702);
        }
        realm.world.doors = vec![door];
        for seconds in [0, 40, 100, 160] {
            assert!(pulled_down(&mut realm, seconds).is_empty(), "{door}");
        }
    }
}

/// A villager in the yard who does `task`; only the House leads out.
fn villager_shut_in(task: UnitTask) -> Kingdom {
    let mut realm = shut_in(0);
    let mut villager = unit_of(300, UnitKind::Villager, YARD);
    villager.task = task;
    realm.world.units.push(villager);
    realm.world.doors = vec![HOUSE];
    realm
}

#[test]
fn a_jobless_villager_is_let_out_and_one_at_work_in_its_yard_is_not() {
    for (task, pulled) in [
        (UnitTask::Idle, vec![HOUSE]),
        (UnitTask::Carrying, vec![HOUSE]),
        (UnitTask::Farming, vec![]),
        (UnitTask::Gathering, vec![]),
    ] {
        let mut realm = villager_shut_in(task);
        assert!(pulled_down(&mut realm, 0).is_empty(), "it may still open");
        assert_eq!(pulled_down(&mut realm, 60), pulled, "{task:?}");
    }
}

#[test]
fn a_dear_way_out_is_not_opened_for_one_villager() {
    let mut realm = villager_shut_in(UnitTask::Idle);
    realm.world.doors = vec![MILL];
    for seconds in [0, 60, 120] {
        assert!(pulled_down(&mut realm, seconds).is_empty());
    }
}
