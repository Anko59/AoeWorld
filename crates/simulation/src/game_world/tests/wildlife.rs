mod arrows;
mod carcass;
mod continuation;
mod flee;
mod predators;
use super::*;
use crate::{AnimalKind, EconomyError, UnitTask};

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}
fn run(w: &mut GameWorld, ticks: u32) {
    for _ in 0..ticks {
        w.advance();
    }
}

#[test]
fn only_the_owner_can_herd_a_living_sheep_and_its_walk_stops_at_destination() {
    let mut w = world();
    w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
    let sheep = w.spawn_animal(AnimalKind::Sheep, at(101, 100)).unwrap();
    w.advance();
    assert!(w.issue_herd(PlayerId(1), sheep, at(102, 100)).is_err());
    w.issue_herd(PlayerId(0), sheep, at(103, 100)).unwrap();
    w.advance();
    assert!(w.animal(sheep).unwrap().moving);
    run(&mut w, 100);
    assert_eq!(w.animal(sheep).unwrap().position, at(103, 100));
    assert!(!w.animal(sheep).unwrap().moving);
}

#[test]
fn deer_six_tiles_away_keeps_hunting_task_in_approach_updates() {
    let mut w = world();
    let start = at(100, 100);
    let worker = w.spawn_villager(PlayerId(0), start).unwrap();
    let deer = w.spawn_animal(AnimalKind::Deer, at(106, 100)).unwrap();
    w.issue_hunt(PlayerId(0), &[worker], deer).unwrap();
    for _ in 0..20 {
        let changed = w.advance();
        let hunter = w.unit(worker).unwrap();
        assert!(hunter.moving);
        assert_eq!(hunter.task, UnitTask::Hunting);
        assert_eq!(w.hunting_target(worker), Some(deer));
        assert_eq!(changed.iter().find(|u| u.id == worker), Some(&hunter));
    }
    assert_ne!(w.unit(worker).unwrap().position, start);
}

#[test]
fn boar_fights_back_and_kills_a_lone_hunter() {
    let mut w = world();
    let worker = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
    let boar = w.spawn_animal(AnimalKind::Boar, at(101, 100)).unwrap();
    w.issue_hunt(PlayerId(0), &[worker], boar).unwrap();
    w.start_match_statistics(None);
    run(&mut w, 20 * 20);
    assert!(w.unit(worker).is_none_or(|u| u.hp == 0));
    assert!(w.animal(boar).unwrap().hp > 0);
    let stats = w.take_match_statistics();
    assert_eq!(stats.realms[0].losses, 1);
    assert_eq!(stats.realms[0].kills, 0);
    assert!(stats.pairs.is_empty());
}

#[test]
fn unattended_carcass_decays_without_creating_carried_food() {
    let mut w = world();
    let worker = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
    let sheep = w.spawn_animal(AnimalKind::Sheep, at(101, 100)).unwrap();
    w.issue_hunt(PlayerId(0), &[worker], sheep).unwrap();
    for _ in 0..200 {
        w.advance();
        if w.animal(sheep).unwrap().hp == 0 {
            break;
        }
    }
    assert_eq!(w.animal(sheep).unwrap().hp, 0);
    w.issue_move(worker, at(110, 100)).unwrap();
    let food = w.animal(sheep).unwrap().food_remaining;
    run(&mut w, 20 * 30);
    assert!(w.animal(sheep).unwrap().food_remaining < food);
    assert_eq!(w.unit(worker).unwrap().carried, None);
}

#[test]
fn hunt_validates_entire_group_and_move_cancels_it() {
    let mut w = world();
    let worker = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
    let enemy = w.spawn_villager(PlayerId(1), at(100, 101)).unwrap();
    let sheep = w.spawn_animal(AnimalKind::Sheep, at(101, 100)).unwrap();
    assert_eq!(
        w.issue_hunt(PlayerId(0), &[worker, enemy], sheep),
        Err(EconomyError::NotOwner)
    );
    assert_eq!(w.unit(worker).unwrap().task, UnitTask::Idle);
    assert!(w.issue_hunt(PlayerId(0), &[], sheep).is_err());
    w.issue_hunt(PlayerId(0), &[worker], sheep).unwrap();
    w.issue_move(worker, at(95, 100)).unwrap();
    run(&mut w, 100);
    assert_eq!(w.animal(sheep).unwrap().hp, 7);
}

#[test]
fn wildlife_replay_matches_every_tick_and_hash_includes_animal_state() {
    fn setup() -> GameWorld {
        let mut w = world();
        let v = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
        let b = w.spawn_animal(AnimalKind::Boar, at(101, 100)).unwrap();
        w.spawn_animal(AnimalKind::Deer, at(102, 101)).unwrap();
        w.issue_hunt(PlayerId(0), &[v], b).unwrap();
        w
    }
    let (mut a, mut b) = (setup(), setup());
    for _ in 0..500 {
        a.advance();
        b.advance();
        assert_eq!(a.canonical_hash(), b.canonical_hash());
    }
    b.spawn_animal(AnimalKind::Sheep, at(200, 200)).unwrap();
    assert_ne!(a.canonical_hash(), b.canonical_hash());
}

#[test]
fn village_spawns_a_deterministic_local_wildlife_kit() {
    let mut w = world();
    w.initialize_village(PlayerId(0), TileCoord::new(100, 100))
        .unwrap();
    let counts = [AnimalKind::Sheep, AnimalKind::Boar, AnimalKind::Deer]
        .map(|kind| w.animals().filter(|a| a.kind == kind).count());
    assert!([[8, 3, 6], [7, 4, 4]].contains(&counts));
    assert!(
        w.animals()
            .all(|a| w.tile_passable(a.position.tile_floor()))
    );
}

#[test]
fn hunting_rejects_scouts_dead_workers_duplicates_and_owned_enemy_sheep() {
    let mut w = world();
    let scout = w.spawn_unit(PlayerId(0), at(100, 100)).unwrap();
    let enemy = w.spawn_villager(PlayerId(1), at(101, 100)).unwrap();
    let sheep = w.spawn_animal(AnimalKind::Sheep, at(102, 100)).unwrap();
    w.advance();
    assert_eq!(w.animal(sheep).unwrap().owner, Some(PlayerId(1)));
    assert_eq!(
        w.issue_hunt(PlayerId(0), &[scout], sheep),
        Err(EconomyError::NotOwner)
    );
    assert_eq!(
        w.issue_hunt(PlayerId(1), &[enemy, enemy], sheep),
        Err(EconomyError::OrderTooLarge)
    );
    let wolf = w.spawn_animal(AnimalKind::Wolf, at(104, 100)).unwrap();
    assert_eq!(
        w.issue_hunt(PlayerId(0), &[scout], wolf),
        Err(EconomyError::WrongUnitKind)
    );
    let index = w.lookup[&enemy];
    w.kill_unit(index);
    assert_eq!(
        w.issue_hunt(PlayerId(1), &[enemy], wolf),
        Err(EconomyError::UnknownEntity)
    );
}

#[test]
fn repeat_hunt_orders_do_not_accelerate_slaughter() {
    fn setup() -> (GameWorld, EntityId, EntityId) {
        let mut w = world();
        let v = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
        let a = w.spawn_animal(AnimalKind::Sheep, at(101, 100)).unwrap();
        w.issue_hunt(PlayerId(0), &[v], a).unwrap();
        (w, v, a)
    }
    let (mut a, v, sheep) = setup();
    let (mut b, _, _) = setup();
    for _ in 0..80 {
        a.issue_hunt(PlayerId(0), &[v], sheep).unwrap();
        a.advance();
        b.advance();
        assert_eq!(a.animal(sheep).unwrap().hp, b.animal(sheep).unwrap().hp);
    }
}

#[test]
fn switching_between_hunting_and_combat_keeps_the_units_hit_timer() {
    let mut w = world();
    let worker = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
    let enemy = w.spawn_villager(PlayerId(1), at(100, 101)).unwrap();
    let sheep = w.spawn_animal(AnimalKind::Sheep, at(101, 100)).unwrap();
    w.issue_hunt(PlayerId(0), &[worker], sheep).unwrap();
    w.advance();
    assert_eq!(w.animal(sheep).unwrap().hp, 4);
    w.issue_attack(PlayerId(0), worker, enemy).unwrap();
    w.advance();
    assert_eq!(w.unit(enemy).unwrap().hp, 25);
    w.issue_hunt(PlayerId(0), &[worker], sheep).unwrap();
    w.advance();
    assert_eq!(w.animal(sheep).unwrap().hp, 4);
    run(&mut w, 38);
    assert_eq!(w.animal(sheep).unwrap().hp, 1);
}
