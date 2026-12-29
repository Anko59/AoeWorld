//! The muster (#2134): an idle soldier that belongs to no army goes to the
//! Captain's army after a minute idle, else to the military building nearest
//! the Town Center. Villagers are never mustered.
use aoe_sdk::{CaptainState, UnitKind};

use super::{Sent, castle_base, castle_stock, world_of};
use crate::brain::Brain;
use crate::config::Config;

use crate::tests::fake::{FakeWorld, soldier, unit_of};
use crate::tests::play::play;
use crate::view::{Economy, Tile, Unit};

const SOLDIER: u32 = 500;
const CAPTAIN: u32 = 902;
const ARMY_TILE: Tile = (120, 120);

fn rich() -> Economy {
    castle_stock((3000, 900, 3000, 900), 70, 150)
}

fn captain(army: u16, tile: Tile) -> Unit {
    Unit {
        army_size: Some(army),
        captain_state: Some(CaptainState::Idle),
        ..unit_of(CAPTAIN, UnitKind::Captain, tile)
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
fn test_muster_sends_a_soldier_idle_a_minute_to_the_captains_army() {
    let (mut units, buildings) = castle_base(40, 0);
    units.push(captain(40, ARMY_TILE));
    units.push(soldier(SOLDIER, (150, 150)));
    let mut world = world_of(units, buildings, rich());
    let mut brain = Brain::new(Config::default());
    let moves = decide_twice(&mut world, &mut brain, 61);
    let muster = sent_to_muster(&moves, SOLDIER);
    assert_eq!(muster.len(), 1, "{moves:?}");
    assert_eq!(muster[0].1, ARMY_TILE, "the Captain's army position");
    assert!(muster[0].2, "the muster is an attack move");
}

#[test]
fn unassigned_soldiers_do_not_trickle_out_to_an_understrength_captain() {
    let (mut units, buildings) = castle_base(40, 0);
    units.push(captain(3, ARMY_TILE));
    units.push(soldier(SOLDIER, (150, 150)));
    let mut world = world_of(units, buildings, rich());
    let mut brain = Brain::new(Config::default());
    let moves = decide_twice(&mut world, &mut brain, 61);
    let orders = sent_to_muster(&moves, SOLDIER);
    assert_eq!(orders.len(), 1);
    assert_ne!(orders[0].1, ARMY_TILE);
}
