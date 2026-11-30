//! Count actual idle-separation visits, rather than asserting shared-host timings.
use super::*;

#[test]
fn dense_idle_separation_has_a_fixed_tick_budget() {
    let mut w = world();
    w.set_fog_disabled(true);
    for _ in 0..2_000 {
        w.spawn_villager(PlayerId(0), at(30, 30)).unwrap();
    }
    for _ in 0..16 {
        w.advance();
        assert!(w.idle_spacing.inspected_units <= 32);
    }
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
