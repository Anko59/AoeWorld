//! The corpus configs load, and each canary plays its style through `Brain::decide` (#2409).
use super::{hidden, house, populated, spearmen};
use crate::brain::Brain;
use crate::config::Config;
use crate::corpus;
use crate::tests::fake::{FakeWorld, base, with_context};
use crate::tests::play::play;
use crate::view::Unit;

fn config(name: &str) -> Config {
    let config = corpus::configs()
        .unwrap()
        .into_iter()
        .find(|config| config.name == name)
        .unwrap();
    Config {
        // One hop to the target: the tests read the first orders.
        march_hop_tiles: 10_000,
        ..config
    }
}

fn assault(army: Vec<Unit>) -> FakeWorld {
    let (mut units, ours) = base(10);
    units.extend(army);
    let mut world = populated(units, ours, 25, 40);
    world.enemy_buildings = vec![hidden(house(900, (250, 250)))];
    world
}

#[test]
fn a_turtle_and_an_idle_army_hold_an_army_the_reference_sends() {
    let mut reference = Brain::new(config("reference"));
    play(&assault(spearmen(300, 14, (60, 60))), &mut reference, &[]);
    assert!(reference.board.attacking);
    for name in ["canary-turtle", "canary-idle-army"] {
        let mut brain = Brain::new(config(name));
        let seat = play(&assault(spearmen(300, 14, (60, 60))), &mut brain, &[]);
        assert!(!brain.board.attacking, "{name}");
        assert_eq!(brain.board.stats.get("canary_held_attack"), Some(&1));
        assert!(seat.attacks().iter().all(|a| a.0 < 300), "{name}");
    }
}

#[test]
fn an_all_in_attacks_with_an_army_too_small_for_the_reference() {
    let world = assault(spearmen(300, 5, (60, 60)));
    let mut reference = Brain::new(config("reference"));
    play(&world, &mut reference, &[]);
    assert!(!reference.board.attacking);
    let mut brain = Brain::new(config("canary-all-in"));
    play(&world, &mut brain, &[]);
    assert!(brain.board.attacking);
    assert_eq!(brain.board.stats.get("canary_all_in_launch"), Some(&1));
}

#[test]
fn a_hoarder_leaves_nothing_affordable_at_the_start_of_every_decision() {
    let (units, buildings) = base(10);
    let world = populated(units, buildings, 25, 40);
    for (name, locked) in [("reference", false), ("canary-hoarder", true)] {
        let config = config(name);
        let mut board = Default::default();
        let (spent, _) = with_context(&world, &[], &mut board, &config, |ctx| {
            config.strategy.landing(ctx).unwrap();
            ctx.spent
        });
        assert_eq!(spent.iter().all(|&s| s >= 1 << 30), locked, "{name}");
    }
}

#[test]
fn a_bridgeless_finisher_skips_every_bridge_and_landing_step() {
    let mut brain = Brain::new(config("canary-bridgeless"));
    play(&assault(spearmen(300, 14, (60, 60))), &mut brain, &[]);
    assert_eq!(
        brain.board.stats.get("canary_skipped_bridge_step"),
        Some(&1)
    );
    assert_eq!(
        brain.board.stats.get("canary_skipped_landing_step"),
        Some(&1)
    );
    assert!(brain.board.attacking);
}
