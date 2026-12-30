//! `ai/tests/test_predator_defence.py`: predators are threats to workers,
//! including before an army exists.
use std::collections::BTreeSet;

use aoe_sdk::{AnimalKind, AnimalTask, UnitTask};

use super::step;
use crate::blackboard::Blackboard;
use crate::config::Config;

use crate::tests::fake::{FakeWorld, animal, base};

fn workers_fight_a_predator_together(kind: AnimalKind) {
    let (mut units, buildings) = base(4);
    let scout = units.len() - 1;
    units[scout].x = 200;
    units[scout].y = 200;
    for worker in &mut units[..scout] {
        worker.task = UnitTask::Gathering;
        worker.idle = false;
    }
    let mut wolf = animal(900, (50, 53), kind, 0);
    wolf.task = AnimalTask::Attacking;
    let mut world = FakeWorld::new(units, buildings);
    world.animals = vec![wolf];
    let seat = step(&world, &[], &mut Blackboard::default(), &Config::default());

    let attacks = seat.attacks();
    assert!(attacks.len() >= 3);
    assert_eq!(
        attacks.iter().map(|a| a.1).collect::<BTreeSet<u32>>(),
        BTreeSet::from([900])
    );
}

#[test]
fn test_workers_fight_a_predator_together_when_the_scout_is_away_wolf() {
    workers_fight_a_predator_together(AnimalKind::Wolf);
}

#[test]
fn test_an_unprovoked_boar_is_left_alone() {
    let (units, buildings) = base(3);
    let mut world = FakeWorld::new(units, buildings);
    world.animals = vec![animal(900, (50, 53), AnimalKind::Boar, 100)];
    let seat = step(&world, &[], &mut Blackboard::default(), &Config::default());
    assert!(seat.orders.is_empty());
}

#[test]
fn workers_recognise_both_regional_threats_without_new_tactics() {
    workers_fight_a_predator_together(AnimalKind::Jaguar);
    workers_fight_a_predator_together(AnimalKind::Rhinoceros);
}
