//! Units at rest and in fights must not share a spot (#1938).
use super::*;

/// Pairs of living units closer than 90% of the sum of their collision radii.
fn overlapping_pairs(w: &GameWorld, ids: &[EntityId]) -> usize {
    let alive = ids
        .iter()
        .filter_map(|&id| w.unit(id).filter(|u| u.hp > 0))
        .collect::<Vec<_>>();
    let mut pairs = 0;
    for (n, a) in alive.iter().enumerate() {
        for b in &alive[n + 1..] {
            let reach = i64::from(a.kind.collision_radius() + b.kind.collision_radius());
            let reach = reach * 9 / 10;
            if distance(a.position, b.position) < reach * reach {
                pairs += 1;
            }
        }
    }
    pairs
}

fn mixed(
    w: &mut GameWorld,
    player: u16,
    count: i32,
    origin: (i32, i32),
    spread: i32,
) -> Vec<EntityId> {
    (0..count)
        .map(|n| {
            let kind = [UnitKind::Militia, UnitKind::Knight, UnitKind::Villager][n as usize % 3];
            let (x, y) = (origin.0 + n % 10 * spread, origin.1 + n / 10 * spread);
            w.spawn_kind(PlayerId(player), kind, at(x, y)).unwrap()
        })
        .collect()
}

fn stacked_at_rest(count: i32, ticks: usize) -> (usize, usize) {
    let mut w = world();
    w.set_fog_disabled(true);
    let ids = mixed(&mut w, 0, count, (30, 30), 0);
    let before = overlapping_pairs(&w, &ids);
    run(&mut w, ticks);
    (before, overlapping_pairs(&w, &ids))
}

#[test]
fn units_spawned_on_one_point_spread_out_at_rest() {
    let (before, after) = stacked_at_rest(24, 600);
    assert_eq!(after, 0, "rest-spawn pairs {before} -> {after}");
}

#[test]
fn a_large_stack_at_rest_opens_up_without_a_per_tick_cap() {
    // More than a tile can hold (32 bodies): most of the pack must still open.
    let (before, after) = stacked_at_rest(60, 1200);
    assert!(after * 40 < before, "rest-spawn pairs {before} -> {after}");
}

/// A save taken while a stack is still opening must play on exactly like the
/// game that was never saved: the pass keeps no state a snapshot cannot rebuild.
#[test]
fn a_restore_mid_separation_plays_on_like_the_uninterrupted_game() {
    use super::super::snapshot_roundtrip::{flat, roundtrip};
    let build = || {
        let (mut w, start) = flat();
        w.set_fog_disabled(true);
        let (x, y) = (start.x + 6, start.y + 6);
        mixed(&mut w, 0, 40, (x, y), 0);
        mixed(&mut w, 0, 20, (x + 1, y), 0);
        w
    };
    let mut straight = build();
    run(&mut straight, 600);
    let mut saved = build();
    run(&mut saved, 120);
    let (mut restored, _) = roundtrip(&saved, flat().0);
    run(&mut restored, 480);
    // Where every unit stands is the game; a save does not keep the step each
    // unit last took, so the hash of the trailing positions is not compared.
    let positions = |w: &GameWorld| {
        (0..60)
            .map(|n| w.unit(EntityId(n)).map(|u| u.position))
            .collect::<Vec<_>>()
    };
    assert_eq!(positions(&restored), positions(&straight));
}

#[test]
fn a_mass_move_to_one_tile_ends_without_overlaps() {
    let mut w = world();
    w.set_fog_disabled(true);
    let ids = mixed(&mut w, 0, 100, (20, 20), 1);
    for &id in &ids {
        w.issue_move(id, at(60, 60)).unwrap();
    }
    run(&mut w, 3000);
    let after = overlapping_pairs(&w, &ids);
    assert_eq!(after, 0, "mass-move overlapping pairs");
}

#[test]
fn a_melee_fight_ends_without_overlaps() {
    let mut w = world();
    w.set_fog_disabled(true);
    let a = mixed(&mut w, 0, 50, (30, 40), 1);
    let b = mixed(&mut w, 1, 50, (30, 60), 1);
    for &id in &a {
        w.issue_attack_move(id, at(35, 60)).unwrap();
    }
    for &id in &b {
        w.issue_attack_move(id, at(35, 40)).unwrap();
    }
    let all = [a, b].concat();
    let mut worst = 0;
    for tick in 0..2400 {
        w.advance();
        if tick % 50 == 49 {
            worst = worst.max(overlapping_pairs(&w, &all));
        }
    }
    let after = overlapping_pairs(&w, &all);
    let alive = all
        .iter()
        .filter(|&&i| w.unit(i).is_some_and(|u| u.hp > 0))
        .count();
    assert_eq!(
        after, 0,
        "melee final overlaps (worst mid-fight {worst}), {alive} alive"
    );
}

/// Workers decide for many bodies at once; what they do together must stay
/// what they did when each decided after the steps of those before it.
fn spreads_as_if_in_turn(gathering: bool) {
    let piles = || {
        let mut w = world();
        w.set_fog_disabled(true);
        mixed(&mut w, 0, 60, (30, 30), 0);
        mixed(&mut w, 1, 30, (32, 30), 1);
        for n in 0..25 {
            mixed(&mut w, 0, 12, (20 + n % 5 * 9, 50 + n / 5 * 9), 0);
        }
        for index in 0..w.units.len() {
            if gathering && w.units[index].state.kind == UnitKind::Villager {
                w.units[index].state.task = crate::UnitTask::Gathering;
            }
        }
        w
    };
    let places = |w: &GameWorld| w.units().map(|u| u.position).collect::<Vec<_>>();
    let (mut together, mut in_turn) = (piles(), piles());
    let before = places(&together);
    for tick in 1..=80 {
        together.tick = aoe_core::Tick(tick);
        in_turn.tick = aoe_core::Tick(tick);
        let bodies = 0..together.units.len();
        let (mut stepped, mut one_by_one) = (Vec::new(), Vec::new());
        together.advance_spacing_indices(&mut stepped, bodies.clone());
        for index in bodies {
            in_turn.advance_spacing_indices(&mut one_by_one, [index]);
        }
        assert_eq!(stepped, one_by_one, "tick {tick}");
        assert_eq!(places(&together), places(&in_turn), "tick {tick}");
    }
    assert_ne!(places(&together), before);
}

#[test]
fn piles_spread_as_if_one_body_decided_after_the_other() {
    spreads_as_if_in_turn(false);
}

/// Gatherers sample crowd cells of eight tiles, a wider look than a soldier's.
#[test]
fn piles_with_gatherers_spread_as_if_one_body_decided_after_the_other() {
    spreads_as_if_in_turn(true);
}

/// A step judged among bodies looked up once answers as its own sweep does:
/// `step_around_clear` compares the two in every test build. Beside a tile too
/// full to read, nothing is looked up and the sweep decides.
#[test]
fn steps_among_bodies_looked_up_once_answer_as_their_sweeps() {
    let mut w = world();
    w.set_fog_disabled(true);
    let mut ids = mixed(&mut w, 0, 30, (30, 30), 1);
    ids.extend(mixed(&mut w, 1, 30, (31, 31), 1));
    ids.extend(mixed(&mut w, 0, 20, (60, 60), 0));
    let walking = ids.iter().step_by(4).copied().collect::<Vec<_>>();
    for id in walking {
        w.issue_move(id, at(34, 34)).unwrap();
    }
    run(&mut w, 12);
    let mut answers = [0; 2];
    for &id in &ids {
        let index = w.lookup[&id];
        let from = w.units[index].state.position;
        let cells = w.collisions.neighborhood(from, false, 0);
        let around = w.bodies_around(index, 512, &cells).unwrap();
        for dx in (-512..=512).step_by(64) {
            for dy in (-512..=512).step_by(64) {
                if (dx, dy) != (0, 0) {
                    let to = WorldPosition::new(from.x + dx, from.y + dy);
                    answers[usize::from(w.step_around_clear(index, to, &around))] += 1;
                }
            }
        }
    }
    assert!(answers.iter().all(|&n| n > 1000), "{answers:?}");

    let crowded = mixed(&mut w, 0, 40, (80, 80), 0)[0];
    let index = w.lookup[&crowded];
    let cells = w
        .collisions
        .neighborhood(w.units[index].state.position, false, 0);
    assert!(w.bodies_around(index, 512, &cells).is_none());
}
