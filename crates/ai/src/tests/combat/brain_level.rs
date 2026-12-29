//! The combat cases Python plays through `Brain.decide`: `test_logic.py` and
//! `test_review.py`. Each one decides with a whole `Brain`, as `play` does there.
use aoe_sdk::{Order, UnitKind};

use super::{army_moves, hidden, house, populated, spearmen};
use crate::brain::Brain;
use crate::config::Config;

use crate::tests::fake::{FakeWorld, Recorder, base, enemy};
use crate::tests::play::{play, play_fresh};
use crate::view::{Building, Tile, Unit};

/// 14 spearmen at (60, 60), the army of most cases.
fn muster() -> Vec<Unit> {
    spearmen(300, 14, (60, 60))
}

/// Destinations ordered to soldiers 300 and above.
fn army_dests(seat: &Recorder) -> Vec<Tile> {
    army_moves(seat)
        .into_iter()
        .filter(|m| m.0 >= 300)
        .map(|m| m.1)
        .collect()
}

/// Base(10) with `army` and the enemy `buildings`, at population 25 of 40.
fn assault(army: Vec<Unit>, buildings: Vec<Building>) -> FakeWorld {
    let (mut units, ours) = base(10);
    units.extend(army);
    let mut world = populated(units, ours, 25, 40);
    world.enemy_buildings = buildings;
    world
}

#[test]
fn test_a_small_army_keeps_massing_and_a_failing_attack_retreats() {
    let (mut units, buildings) = base(10);
    units.extend(spearmen(300, 5, (60, 60)));
    let world = FakeWorld::new(units, buildings);
    let (mut brain, _) = play_fresh(&world);
    assert!(!brain.board.attacking);
    brain.board.attacking = true;
    brain.board.attack_launch_size = 14;
    play(&world, &mut brain, &[]);
    assert!(!brain.board.attacking);
    assert_eq!(brain.board.stats.get("retreats"), Some(&1));
}

#[test]
fn test_an_army_that_stalls_retries_its_target_after_a_cooldown() {
    let far = hidden(house(900, (250, 250)));
    let mut world = assault(muster(), vec![far.clone()]);
    let mut brain = Brain::new(Config::default());
    let seat = play(&world, &mut brain, &[]);
    assert_eq!(army_dests(&seat).len(), 14);
    // Idle again a second later (stopped short): not re-sent at once.
    world.tick = 120;
    assert!(army_dests(&play(&world, &mut brain, &[])).is_empty());
    // A stalled approach waits before assigning the still-known target again.
    let stall = 100 + 61 * 20;
    world.tick = stall;
    play(&world, &mut brain, &[]);
    assert!(brain.board.cooling(&format!("target:{}", far.id), stall));
    let retry = stall + brain.config.march_stall_seconds * 20 + 1;
    world.tick = retry;
    let seat = play(&world, &mut brain, &[]);
    assert_eq!(brain.board.attack_target, Some(far.id));
    assert!(!army_dests(&seat).is_empty());
}

#[test]
fn test_visible_enemies_across_a_river_do_not_pin_the_army() {
    let (mut units, buildings) = base(12);
    units.extend(spearmen(300, 14, (55, 55)));
    let mut world = populated(units, buildings, 27, 40);
    world.enemies = vec![enemy(900, UnitKind::Spearman, (58, 55))];
    world.route_fn = Some(Box::new(|from, to| (to.0 < 58).then(|| vec![from, to])));
    let (_, seat) = play_fresh(&world);
    assert!(seat.attacks().is_empty());
}

#[test]
fn test_outnumbered_at_home_the_villagers_beside_a_raider_shelter() {
    let (units, mut buildings) = base(6);
    buildings[0].garrison_capacity = 15;
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![enemy(900, UnitKind::Scout, (51, 51))];
    let (calm_brain, calm) = play_fresh(&world);
    assert!(
        !calm
            .orders
            .iter()
            .any(|o| matches!(o, Order::Garrison { .. }))
    );
    assert!(!calm_brain.board.stats.contains_key("villagers_pulled_back"));
    world.enemies = (0..3)
        .map(|i| enemy(800 + i, UnitKind::Spearman, (51, 51 + i as i32)))
        .collect();
    let (brain, seat) = play_fresh(&world);
    let pulled = seat
        .orders
        .iter()
        .filter(|o| matches!(o, Order::Garrison { .. }))
        .count();
    assert!(pulled > 0);
    assert_eq!(
        brain.board.stats.get("villagers_sheltered"),
        Some(&(pulled as u64))
    );
}
