//! Spies (#2133): the simulation hides a disguised enemy Spy from every view; once it is
//! revealed it is an ordinary enemy unit in the world view, and the AI answers it like any
//! other incursion.
use aoe_sdk::UnitKind;

use super::{spearmen, step};
use crate::blackboard::Blackboard;
use crate::config::Config;
use crate::tests::fake::{FakeWorld, base, enemy};

#[test]
fn a_revealed_spy_in_sight_is_attacked_by_the_ai() {
    let (mut units, buildings) = base(3);
    units.extend(spearmen(300, 6, (59, 52)));
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![enemy(800, UnitKind::Spy, (60, 52))];

    let sent = step(&world, &[], &mut Blackboard::default(), &Config::default());

    assert_eq!(
        sent.attacks(),
        (300..306).map(|id| (id, 800)).collect::<Vec<_>>()
    );
}

#[test]
fn no_spy_in_the_view_leaves_the_army_alone() {
    let (mut units, buildings) = base(3);
    units.extend(spearmen(300, 6, (59, 52)));
    let world = FakeWorld::new(units, buildings);

    let sent = step(&world, &[], &mut Blackboard::default(), &Config::default());

    assert!(sent.attacks().is_empty());
}
