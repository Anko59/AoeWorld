mod arrows;
mod carcass;
mod continuation;
mod flee;
mod meat;
mod population;
mod species;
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
fn tournament_bitten_villager_fights_the_wolf() {
    let mut w = world();
    let v = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
    let wolf = w.spawn_animal(AnimalKind::Wolf, at(101, 100)).unwrap();
    let hp = w.animal(wolf).unwrap().hp;
    run(&mut w, 100);
    assert!(w.unit(v).is_none_or(|u| u.last_hit.is_some()));
    assert!(w.animal(wolf).is_none_or(|a| a.hp < hp));
}

#[test]
fn tournament_gored_villager_turns_on_the_boar() {
    let mut w = world();
    let v = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
    let boar = w.spawn_animal(AnimalKind::Boar, at(101, 100)).unwrap();
    // One blow that is no hunt order: the boar turns on who struck it.
    w.strike_animal(boar, v, 1);
    let hp = w.animal(boar).unwrap().hp;
    run(&mut w, 100);
    assert!(w.animal(boar).is_none_or(|a| a.hp < hp));
}

#[test]
fn a_villager_ordered_to_walk_keeps_walking_past_a_wolf() {
    let mut w = world();
    let v = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
    let wolf = w.spawn_animal(AnimalKind::Wolf, at(101, 100)).unwrap();
    let hp = w.animal(wolf).unwrap().hp;
    w.issue_move(v, at(130, 100)).unwrap();
    run(&mut w, 30);
    assert_eq!(w.animal(wolf).unwrap().hp, hp);
}

#[test]
fn a_bitten_villager_keeps_its_load_and_hits_back_where_it_stands() {
    let mut w = world();
    let v = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
    let load = Some(crate::CarriedResource {
        kind: aoe_map::ResourceKind::Wood,
        amount: 7,
    });
    let index = w.lookup[&v];
    w.units[index].state.carried = load;
    let wolf = w.spawn_animal(AnimalKind::Wolf, at(101, 100)).unwrap();
    let hp = w.animal(wolf).unwrap().hp;
    let stood = w.unit(v).unwrap().position;
    run(&mut w, 100);
    assert!(w.animal(wolf).is_none_or(|a| a.hp < hp));
    let after = w.unit(v).unwrap();
    assert_eq!((after.carried, after.position), (load, stood));
}
