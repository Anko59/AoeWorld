use super::*;

#[test]
fn the_first_short_exit_needs_only_one_clearance_check() {
    let mut visits = vec![];
    let result = separation_step(
        WorldPosition::new(0, 0),
        &[(99, 0, 100)],
        |dx, dy, squeeze| {
            visits.push((dx, dy, squeeze));
            true
        },
    );
    assert_eq!(result, Separation::Step(0, 16));
    assert_eq!(visits, [(0, 16, false)]);
}

#[test]
fn partial_progress_precedes_squeezing_even_at_a_blocked_exit() {
    let position = WorldPosition::new(1024, 1024);
    let bodies = [(1024, 1024, 200)];
    let mut visits = Vec::new();
    let result = separation_step(position, &bodies, |x, y, squeeze| {
        visits.push((x, y, squeeze));
        squeeze || (x, y) == (128, 0)
    });
    assert_eq!(result, Separation::Step(128, 0));
    assert!(visits.iter().all(|&(_, _, squeeze)| !squeeze));
    assert_eq!(
        separation_step(position, &bodies, |_, _, squeeze| squeeze),
        Separation::Step(256, 0)
    );
    assert_eq!(
        separation_step(position, &bodies, |_, _, _| false),
        Separation::Blocked
    );
    assert_eq!(
        separation_step(position, &[], |_, _, _| panic!()),
        Separation::Still
    );
}

#[test]
fn each_phase_drains_only_its_ids_in_order_across_words() {
    let mut spacing = IdleSpacing::default();
    let tile = TileCoord::new(50, 50);
    for id in (250..=270).rev().map(EntityId) {
        spacing.insert(id, tile);
        spacing.wake(id);
    }
    spacing.wake_around(tile);
    spacing.remove(EntityId(255), tile);
    for phase in [2, 0, 3, 1] {
        let expected = (250..=270)
            .filter(|&id| id != 255 && id % 4 == phase as u32)
            .map(EntityId)
            .collect::<Vec<_>>();
        assert_eq!(spacing.take_woken(phase), expected);
        assert!(spacing.take_woken(phase).is_empty());
    }
}

#[test]
fn a_boxed_in_idle_unit_retries_on_its_next_phase_without_an_external_wake() {
    use aoe_core::{PlayerId, WorldConfig};
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    let at = WorldPosition::from_tile_center(TileCoord::new(50, 50)).unwrap();
    let lower = w.spawn_villager(PlayerId(0), at).unwrap();
    let higher = w.spawn_villager(PlayerId(0), at).unwrap();
    assert!(lower < higher);
    for y in 49..=51 {
        for x in 49..=51 {
            w.economy.blocked_tiles.insert(TileCoord::new(x, y));
        }
    }
    w.tick.0 = u64::from(higher.0) % 4;
    let mut changed = Vec::new();
    w.advance_spacing(&mut changed);
    assert_eq!(w.idle_spacing.inspected_units, 1);
    assert!(changed.is_empty());
    assert_eq!(w.unit(higher).unwrap().position, at);
    // Alter only the test footprint. No movement or notification can
    // enrol this unit again between visits.
    for y in 49..=51 {
        for x in 49..=51 {
            w.economy.blocked_tiles.remove(&TileCoord::new(x, y));
        }
    }
    w.tick.0 += 4;
    w.advance_spacing(&mut changed);
    assert_eq!(changed, [higher]);
    assert_ne!(w.unit(higher).unwrap().position, at);
}
