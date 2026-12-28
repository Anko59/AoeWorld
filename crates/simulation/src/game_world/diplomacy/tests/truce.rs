mod fighting;

use super::*;
use crate::game_world::{DiplomacyEventKind, EconomyError};

/// Two soldiers of two realms side by side.
fn duel(world: &mut GameWorld) -> (EntityId, EntityId) {
    let mine = world.spawn_militia(FIRST, at(100, 100)).unwrap();
    let theirs = world.spawn_militia(SECOND, at(101, 100)).unwrap();
    (mine, theirs)
}

fn run(world: &mut GameWorld, ticks: u64) {
    for _ in 0..ticks {
        world.advance();
    }
}

#[test]
fn nobody_attacks_during_a_truce_and_fighting_returns_after_it() {
    let mut world = world();
    let (mine, theirs) = duel(&mut world);
    world.agree_truce(FIRST, SECOND, 100).unwrap();
    let full = world.unit(theirs).unwrap().hp;

    assert!(world.attack_goal(theirs, FIRST).is_none());
    run(&mut world, 90);
    assert_eq!(world.unit(theirs).unwrap().hp, full);
    assert_eq!(world.unit(mine).unwrap().hp, full);

    run(&mut world, 200);
    assert!(world.truce_until(FIRST, SECOND).is_none());
    assert!(world.unit(theirs).is_none_or(|u| u.hp < full));
}

#[test]
fn a_truce_cannot_be_broken_and_is_kept_in_the_list_and_in_a_save() {
    let mut world = world();
    world.agree_truce(SECOND, FIRST, 500).unwrap();

    assert_eq!(
        world.set_diplomatic_stance(FIRST, SECOND, DiplomaticStance::Enemy),
        Err(EconomyError::DiplomacyTruce)
    );
    assert!(!world.at_war(FIRST, SECOND));
    let events = world.diplomacy_events();
    assert_eq!(events.len(), 1);
    assert!(matches!(events[0].kind, DiplomacyEventKind::Truce { .. }));

    let config = WorldConfig::new(256, 256, Seed(7)).unwrap();
    let mut loaded = GameWorld::new(config).unwrap();
    let saved = world.snapshot([0; 32]).unwrap();
    loaded.restore_snapshot(&saved, [0; 32], &|| false).unwrap();
    assert_eq!(
        loaded.truce_until(FIRST, SECOND),
        world.truce_until(FIRST, SECOND)
    );
    assert_eq!(loaded.diplomacy_events(), world.diplomacy_events());
}

#[test]
fn a_truce_opens_trade_between_the_two_realms_until_it_expires() {
    let mut world = world();
    assert!(!world.trades_with(FIRST, SECOND));
    world.agree_truce(FIRST, SECOND, 100).unwrap();
    assert!(world.trades_with(FIRST, SECOND));
    assert!(world.trades_with(SECOND, FIRST));
    assert!(!world.trades_with(FIRST, FIRST));
    run(&mut world, 100);
    assert!(!world.trades_with(FIRST, SECOND));
}
