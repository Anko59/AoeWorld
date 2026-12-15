//! The muster (#2134): an idle soldier that belongs to no army goes to the
//! General's army after a minute idle, else to the military building nearest
//! the Town Center. Villagers are never mustered.
use aoe_sdk::{BuildingKind, GeneralState, UnitKind};

use super::{Sent, castle_base, castle_stock, world_of};
use crate::brain::Brain;
use crate::config::Config;
use crate::geometry::dist;
use crate::tests::fake::{FakeWorld, soldier, unit_of};
use crate::tests::play::play;
use crate::view::{Economy, Tile, Unit};

const SOLDIER: u32 = 500;
const GENERAL: u32 = 902;
const ARMY_TILE: Tile = (120, 120);

fn rich() -> Economy {
    castle_stock((3000, 900, 3000, 900), 70, 150)
}

fn general(army: u16, tile: Tile) -> Unit {
    Unit {
        army_size: Some(army),
        general_state: Some(GeneralState::Idle),
        ..unit_of(GENERAL, UnitKind::General, tile)
    }
}

/// `(members, target, attack move)` of every formation move that names `id`.
fn sent_to_muster(moves: &[(Vec<u32>, Tile, bool)], id: u32) -> Vec<(Vec<u32>, Tile, bool)> {
    moves
        .iter()
        .filter(|(members, ..)| members.contains(&id))
        .cloned()
        .collect()
}

/// One decision now, then one `seconds` later on the same brain; the formation
/// moves the later decision sent.
fn decide_twice(
    world: &mut FakeWorld,
    brain: &mut Brain,
    seconds: u64,
) -> Vec<(Vec<u32>, Tile, bool)> {
    play(world, brain, &[]);
    world.tick += seconds * 20;
    play(world, brain, &[]).orders.formation_moves()
}

#[test]
fn test_muster_sends_a_soldier_idle_a_minute_to_the_generals_army() {
    let (mut units, buildings) = castle_base(40, 0);
    units.push(general(40, ARMY_TILE));
    units.push(soldier(SOLDIER, (150, 150)));
    let mut world = world_of(units, buildings, rich());
    let mut brain = Brain::new(Config::default());
    let moves = decide_twice(&mut world, &mut brain, 61);
    let muster = sent_to_muster(&moves, SOLDIER);
    assert_eq!(muster.len(), 1, "{moves:?}");
    assert_eq!(muster[0].1, ARMY_TILE, "the General's army position");
    assert!(muster[0].2, "the muster is an attack move");
}

#[test]
fn test_muster_leaves_a_soldier_idle_only_30_seconds_where_it_stands() {
    let (mut units, buildings) = castle_base(40, 0);
    units.push(general(40, ARMY_TILE));
    units.push(soldier(SOLDIER, (150, 150)));
    let mut world = world_of(units, buildings, rich());
    let mut brain = Brain::new(Config::default());
    let moves = decide_twice(&mut world, &mut brain, 30);
    assert!(sent_to_muster(&moves, SOLDIER).is_empty(), "{moves:?}");
}

#[test]
fn test_muster_does_not_reorder_a_soldier_already_in_an_army() {
    let (mut units, buildings) = castle_base(40, 0);
    units.push(general(40, ARMY_TILE));
    units.push(Unit {
        commanded_by: Some(GENERAL),
        ..soldier(SOLDIER, (150, 150))
    });
    let mut world = world_of(units, buildings, rich());
    let mut brain = Brain::new(Config::default());
    let moves = decide_twice(&mut world, &mut brain, 61);
    assert!(sent_to_muster(&moves, SOLDIER).is_empty(), "{moves:?}");
}

#[test]
fn test_muster_without_a_general_goes_to_the_military_building_nearest_the_town_center() {
    let (mut units, buildings) = castle_base(40, 0);
    units.push(soldier(SOLDIER, (150, 150)));
    let mut world = world_of(units, buildings, rich());
    let home = world.town_center_center();
    let expected = world
        .buildings
        .iter()
        .filter(|b| {
            matches!(
                b.kind,
                BuildingKind::Barracks
                    | BuildingKind::Stable
                    | BuildingKind::ArcheryRange
                    | BuildingKind::Castle
            )
        })
        .min_by(|a, b| dist(a.center(), home).total_cmp(&dist(b.center(), home)))
        .map(|b| b.rally_position.unwrap_or(b.center()))
        .expect("a military building");
    let mut brain = Brain::new(Config::default());
    let moves = decide_twice(&mut world, &mut brain, 61);
    let muster = sent_to_muster(&moves, SOLDIER);
    assert_eq!(muster.len(), 1, "{moves:?}");
    assert_eq!(muster[0].1, expected);
}

#[test]
fn test_muster_never_sends_a_villager() {
    let (mut units, buildings) = castle_base(40, 0);
    units.push(general(40, ARMY_TILE));
    let villagers: Vec<u32> = units
        .iter()
        .filter(|u| u.kind == UnitKind::Villager)
        .map(|u| u.id)
        .collect();
    assert!(!villagers.is_empty());
    let mut world = world_of(units, buildings, rich());
    let mut brain = Brain::new(Config::default());
    let moves = decide_twice(&mut world, &mut brain, 61);
    assert!(
        moves
            .iter()
            .all(|(members, ..)| members.iter().all(|id| !villagers.contains(id))),
        "{moves:?}"
    );
}
