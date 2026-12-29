//! Dark Age combat: damage, time to kill, approach, retaliation and death.
mod castle;
use super::*;
use crate::{DamageKind, EconomyError, UnitTask};

mod acquisition;
mod approach;
mod building_contact;
mod buildings;
mod delete;
mod garrison;
mod hidden_bonuses;
mod hills_tests;
mod military;
mod research_tests;
mod scale;
mod tower_budget;

pub(super) fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

pub(super) fn advance(world: &mut GameWorld, ticks: u32) {
    for _ in 0..ticks {
        world.advance();
    }
}

/// Advances until `done` holds and returns the tick count it took.
pub(super) fn ticks_until(
    world: &mut GameWorld,
    limit: u32,
    done: impl Fn(&GameWorld) -> bool,
) -> u32 {
    for tick in 1..=limit {
        world.advance();
        if done(world) {
            return tick;
        }
    }
    panic!("condition not reached within {limit} ticks");
}

/// A player-0 militia and an adjacent player-1 villager.
fn duel() -> (GameWorld, EntityId, EntityId) {
    let mut world = world();
    let militia = world.spawn_militia(PlayerId(0), at(100, 100)).unwrap();
    let villager = world.spawn_villager(PlayerId(1), at(101, 100)).unwrap();
    (world, militia, villager)
}

#[test]
fn an_attacker_chases_a_target_that_walks_away_and_stops() {
    let mut world = world();
    let militia = world.spawn_militia(PlayerId(0), at(100, 100)).unwrap();
    let villager = world.spawn_villager(PlayerId(1), at(106, 100)).unwrap();
    world.issue_move(villager, at(110, 104)).unwrap();
    world.issue_attack(PlayerId(0), militia, villager).unwrap();
    ticks_until(&mut world, 1_200, |w| w.unit(villager).unwrap().hp < 25);
    assert_eq!(world.unit(militia).unwrap().attack_target, Some(villager));
}
