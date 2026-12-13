//! Count actual idle-separation visits, rather than asserting shared-host timings.
use super::*;

#[test]
fn dense_idle_separation_costs_work_in_proportion_to_overlaps_and_then_none() {
    let mut w = world();
    w.set_fog_disabled(true);
    for _ in 0..2_000 {
        w.spawn_villager(PlayerId(0), at(30, 30)).unwrap();
    }
    // No per-tick cap: a quarter of the stack is looked at on the first tick.
    w.advance();
    let first = w.idle_spacing.inspected_units;
    assert!(first >= 250, "{first} visits");
    // A settled crowd is asleep: after the pack has spread, no unit is visited
    // unless a neighbour moves.
    let mut total = 0;
    for _ in 0..4_000 {
        w.advance();
        total += w.idle_spacing.inspected_units;
    }
    let mut late = 0;
    for _ in 0..8 {
        w.advance();
        late += w.idle_spacing.inspected_units;
    }
    assert!(total > 0 && late <= 8 * 32, "{late} visits when settled");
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
