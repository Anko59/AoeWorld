//! Dark Age combat: damage, time to kill, approach, retaliation and death.
mod castle;
use super::*;
use crate::{DamageKind, EconomyError, UNIT_COMBAT, UnitTask, damage_dealt};

mod acquisition;
mod approach;
mod building_contact;
mod buildings;
mod delete;
pub(crate) mod engage;
mod garrison;
mod hidden_bonuses;
mod hills_tests;
mod military;
mod research_tests;
mod scale;
mod telemetry_tests;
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
fn damage_is_attack_minus_the_matching_armour_with_a_floor_of_one() {
    assert_eq!(damage_dealt(4, DamageKind::Melee, 0, 1), 4);
    assert_eq!(damage_dealt(4, DamageKind::Melee, 3, 5), 1);
    assert_eq!(damage_dealt(3, DamageKind::Melee, 9, 0), 1);
    assert_eq!(damage_dealt(6, DamageKind::Pierce, 0, 2), 4);
    assert_eq!(damage_dealt(0, DamageKind::Melee, 0, 0), 1);
}

#[test]
fn spawned_units_start_at_full_hit_points_without_a_target() {
    let (world, militia, villager) = duel();
    let (m, v) = (world.unit(militia).unwrap(), world.unit(villager).unwrap());
    assert_eq!(
        (m.hp, m.max_hp, m.attack_target, m.last_hit),
        (40, 40, None, None)
    );
    assert_eq!((v.hp, v.max_hp), (25, 25));
}

#[test]
fn military_attack_orders_can_kill_wildlife_and_death_has_authoritative_timing() {
    let mut w = world();
    let militia = w.spawn_militia(PlayerId(0), at(100, 100)).unwrap();
    let sheep = w
        .spawn_animal(crate::AnimalKind::Sheep, at(101, 100))
        .unwrap();
    w.issue_attack(PlayerId(0), militia, sheep).unwrap();
    ticks_until(&mut w, 100, |w| w.animal(sheep).unwrap().hp == 0);
    let dead = w.animal(sheep).unwrap();
    assert_eq!(dead.death_tick, Some(w.tick()));
    assert!(!dead.moving);
    let (mut w, militia, victim) = duel();
    w.issue_attack(PlayerId(0), militia, victim).unwrap();
    ticks_until(&mut w, 500, |w| w.unit(victim).unwrap().hp == 0);
    let died = w.tick();
    assert_eq!(w.unit(victim).unwrap().death_tick, Some(died));
    advance(&mut w, 40);
    assert!(
        w.unit(victim).is_some(),
        "the corpse survives the die animation"
    );
    advance(&mut w, crate::CORPSE_SECONDS * 20);
    assert!(w.unit(victim).is_none());
}

#[test]
fn a_militia_kills_a_villager_in_seven_hits_two_seconds_apart() {
    let (mut world, militia, villager) = duel();
    world.issue_attack(PlayerId(0), militia, villager).unwrap();
    let first = ticks_until(&mut world, 5, |w| w.unit(villager).unwrap().hp < 25);
    assert_eq!(first, 1);
    assert_eq!(world.unit(villager).unwrap().hp, 21);
    advance(&mut world, 39);
    assert_eq!(world.unit(villager).unwrap().hp, 21);
    advance(&mut world, 1);
    assert_eq!(world.unit(villager).unwrap().hp, 17);
    // Hits land on ticks 1, 41, ..., 241: the seventh drops 1 HP to 0.
    advance(&mut world, 199);
    assert_eq!(world.unit(villager).unwrap().hp, 1);
    advance(&mut world, 1);
    let dead = world.unit(villager).unwrap();
    assert_eq!((dead.hp, dead.task), (0, UnitTask::Dying));
    // The villager fought back three damage every two seconds meanwhile.
    assert_eq!(world.unit(militia).unwrap().hp, 40 - 6 * 3);
    assert_eq!(world.unit(militia).unwrap().attack_target, None);
    assert_eq!(world.unit(militia).unwrap().task, UnitTask::Idle);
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

#[test]
fn a_move_order_cancels_an_attack() {
    let (mut world, militia, villager) = duel();
    world.issue_attack(PlayerId(0), militia, villager).unwrap();
    advance(&mut world, 1);
    world.issue_move(militia, at(90, 100)).unwrap();
    assert_eq!(world.unit(militia).unwrap().attack_target, None);
    advance(&mut world, 100);
    assert_eq!(world.unit(villager).unwrap().hp, 21);
}
