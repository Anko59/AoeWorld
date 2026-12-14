//! Count actual idle-separation visits, rather than asserting shared-host timings.
use super::*;

#[test]
fn dense_idle_separation_costs_work_in_proportion_to_overlaps_and_then_none() {
    let mut w = world();
    w.set_fog_disabled(true);
    for _ in 0..300 {
        w.spawn_villager(PlayerId(0), at(30, 30)).unwrap();
    }
    // No per-tick cap: every unit of the tick's phase is looked at at once.
    w.advance();
    let first = w.idle_spacing.inspected_units;
    assert!(first >= 75, "{first} visits");
    // A settled crowd is asleep: once the pack has opened, a woken unit is
    // visited only when a neighbour moves, so no tick wakes anyone.
    run(&mut w, 4_000);
    let mut late = 0;
    for _ in 0..8 {
        w.advance();
        late += w.idle_spacing.woken_visits;
    }
    assert_eq!(late, 0, "{late} woken visits when settled");
}

/// A walker is not in the idle index, so nothing woke the working villagers
/// beside its way and their `yield_to_mover` nudge never ran once they settled.
#[test]
fn a_walker_passing_a_settled_crowd_wakes_it() {
    let mut w = world();
    w.set_fog_disabled(true);
    for n in 0..6 {
        w.spawn_villager(PlayerId(0), at(30 + n % 2, 30 + n / 2))
            .unwrap();
    }
    run(&mut w, 4_000);
    let mut quiet = 0;
    for _ in 0..8 {
        w.advance();
        quiet += w.idle_spacing.woken_visits;
    }
    assert_eq!(quiet, 0, "the crowd must be settled first");
    let walker = w.spawn_villager(PlayerId(0), at(30, 24)).unwrap();
    w.issue_move(walker, at(31, 38)).unwrap();
    let mut woken = 0;
    for _ in 0..400 {
        w.advance();
        woken += w.idle_spacing.woken_visits;
    }
    assert!(woken > 0, "the walker passed the crowd and woke nobody");
}

#[test]
fn isolated_idle_population_does_no_separation_work() {
    let config = WorldConfig::new(1_024, 1_024, Seed(7)).unwrap();
    let mut w = GameWorld::new(config).unwrap();
    w.set_fog_disabled(true);
    for n in 0..8_000 {
        w.spawn_unit(PlayerId(0), at(4 + 4 * (n % 200), 4 + 4 * (n / 200)))
            .unwrap();
    }
    for _ in 0..8 {
        assert!(w.advance().is_empty());
        assert_eq!(w.idle_spacing.inspected_units, 0);
    }
}
