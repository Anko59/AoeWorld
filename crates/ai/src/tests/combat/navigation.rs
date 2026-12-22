//! The combat cases of `ai/tests/test_navigation.py`: soldiers walk short land
//! hops, and soldiers in a fight are not recalled to exploration.
use std::{cell::Cell, rc::Rc};

use aoe_sdk::{BuildingKind, UnitKind};

use super::{army_moves, populated, raider, spearmen, step};
use crate::blackboard::Blackboard;
use crate::brain::Brain;
use crate::config::Config;
use crate::geometry::dist;
use crate::tests::fake::{FakeWorld, base, building, enemy, soldier};
use crate::tests::play::play;

#[test]
fn test_engaging_soldiers_are_not_recalled_to_exploration_in_the_same_decision() {
    let (mut units, buildings) = base(12);
    units.extend(spearmen(300, 14, (150, 150)));
    let mut world = populated(units, buildings, 27, 40);
    world.enemies = vec![enemy(900, UnitKind::Spearman, (153, 150))];
    let seat = play(&world, &mut Brain::new(Config::default()), &[]);
    assert!(seat.attacks().iter().any(|a| a.0 >= 300));
    assert!(seat.moves().iter().all(|m| m.0 < 300));
}

#[test]
fn test_far_rally_uses_short_land_hops_and_keeps_a_pause() {
    let (mut units, buildings) = base(12);
    units.push(soldier(300, (200, 55)));
    let world = |tick: u64| {
        let mut world = populated(units.clone(), buildings.clone(), 14, 30);
        world.tick = tick;
        world
    };
    let mut brain = Brain::new(Config::default());
    let seat = play(&world(100), &mut brain, &[]);
    let hops: Vec<_> = army_moves(&seat)
        .into_iter()
        .filter(|m| m.0 == 300)
        .collect();
    assert_eq!(hops.len(), 1);
    assert!(dist((200, 55), hops[0].1) <= 48.0);
    let seat = play(&world(120), &mut brain, &[]);
    assert!(army_moves(&seat).iter().all(|m| m.0 != 300));
    let mut blocked: FakeWorld = world(300);
    blocked.disconnected = true;
    let seat = play(&blocked, &mut brain, &[]);
    assert!(army_moves(&seat).iter().all(|m| m.0 != 300));
}

/// Raiders at a second town that nobody can walk to: the questions asked of
/// the world follow the raiders, not the raiders times the soldiers.
#[test]
fn a_squad_asks_once_about_raiders_it_cannot_reach() {
    let asked = |soldiers: u32| {
        let (mut units, mut buildings) = base(3);
        buildings.push(building(600, BuildingKind::TownCenter, (145, 150)));
        units.extend((0..soldiers).map(|id| soldier(300 + id, (145, 146))));
        let mut world = FakeWorld::new(units, buildings);
        world.enemies = vec![raider(800, (61, 52))];
        let across = |id: u32| enemy(900 + id, UnitKind::Pikeman, (156, 140 + id as i32));
        world.enemies.extend((0..20).map(across));
        world.route_fn = Some(Box::new(|from, to| {
            ((from.0 < 152) == (to.0 < 152)).then(|| FakeWorld::straight(from, to))
        }));
        let count = Rc::new(Cell::new(0));
        let counter = count.clone();
        world.known_fn = Some(Box::new(move |_| {
            counter.set(counter.get() + 1);
            true
        }));
        let sent = step(&world, &[], &mut Blackboard::default(), &Config::default());
        assert!(sent.attacks().iter().all(|(_, target)| *target < 900));
        count.get()
    };
    let (few, many) = (asked(5), asked(200));
    assert!(
        many < few + 200,
        "200 soldiers asked {many} times, 5 asked {few} times"
    );
}
