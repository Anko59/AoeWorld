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
