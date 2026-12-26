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

#[test]
fn shared_selection_slots_stay_connected_and_queue_the_original_click() {
    use aoe_core::{PlayerId, Seed, WorldConfig};
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    for y in 0..256 {
        world.economy.blocked_tiles.insert(TileCoord::new(101, y));
    }
    let ids: Vec<_> = (0..32)
        .map(|i| world.spawn_villager(PlayerId(0), at(50, 80 + i)).unwrap())
        .collect();
    let mut first = SelectionSlots::new(at(100, 100), ids.len());
    let mut second = SelectionSlots::new(at(80, 90), ids.len());
    for &id in &ids {
        world
            .issue_selection_leg(id, &mut first, true, true)
            .unwrap();
    }
    world.share_selection_waypoint(&ids, at(100, 100), true, true);
    for &id in &ids {
        let slot = world.movement_order(id).unwrap().destination;
        assert!(slot.tile_floor().x <= 100);
        assert!(!world.destination_point_reserved(slot, id));
        world
            .issue_selection_leg(id, &mut second, true, false)
            .unwrap();
        assert_eq!(world.movement_order(id).unwrap().destination, slot);
        assert_eq!(
            world.move_waypoints(id),
            [(at(100, 100), true), (at(80, 90), false)]
        );
    }
}

#[test]
fn idle_storage_keeps_the_displaced_body_and_reuses_vacant_slots() {
    let tile = TileCoord::new(1, 2);
    let mut idle = IdleSpacing::default();
    let first = EntityId(17);
    let last = EntityId(70_000);
    assert_eq!(idle.storage_bytes(), 0);
    idle.insert(first, tile);
    idle.insert(last, tile);
    assert!(idle.storage_bytes() >= 70_001 * size_of::<u32>());
    idle.remove(first, tile);
    assert!(!idle.contains(first));
    assert!(idle.contains(last));
    idle.remove(last, tile);
    assert!(!idle.contains(last));
    idle.insert(last, tile);
    assert!(idle.contains(last));
}
