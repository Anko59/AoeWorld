use super::*;

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn independent_piles_keep_the_same_steps_and_publication_order_at_every_width() {
    use aoe_core::{PlayerId, Seed, WorldConfig};

    let replay = || {
        let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
        world.set_fog_disabled(true);
        let mut expected = Vec::new();
        // The last of every four bodies has the same spacing phase.
        // Ninety-seven piles give twelve uneven parts in a single round.
        for i in 0..97 {
            let tile = TileCoord::new(10 + i % 10 * 10, 10 + i / 10 * 10);
            let at = WorldPosition::from_tile_center(tile).unwrap();
            for _ in 0..3 {
                world.spawn_villager(PlayerId(0), at).unwrap();
            }
            expected.push(world.spawn_villager(PlayerId(0), at).unwrap());
        }
        world.tick.0 = u64::from(expected[0].0) % 4;
        let mut changed = Vec::new();
        world.advance_spacing(&mut changed);
        assert_eq!(changed, expected);
        world.canonical_hash()
    };
    let run = |width| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(width)
            .build()
            .unwrap()
            .install(replay)
    };
    let serial = run(1);
    for width in [2, 4, 12] {
        assert_eq!(run(width), serial);
    }
}

#[test]
fn the_first_short_exit_needs_only_one_clearance_check() {
    let mut visits = vec![];
    let result = separation_step(&mut vec![Lower::new(99, 0, 100)], |dx, dy, squeeze| {
        visits.push((dx, dy, squeeze));
        true
    });
    assert_eq!(result, Separation::Step(0, 16));
    assert_eq!(visits, [(0, 16, false)]);
}

#[test]
fn partial_progress_precedes_squeezing_even_at_a_blocked_exit() {
    let mut bodies = vec![Lower::new(0, 0, 200)];
    let mut visits = Vec::new();
    let result = separation_step(&mut bodies, |x, y, squeeze| {
        visits.push((x, y, squeeze));
        squeeze || (x, y) == (128, 0)
    });
    assert_eq!(result, Separation::Step(128, 0));
    assert!(visits.iter().all(|&(_, _, squeeze)| !squeeze));
    assert_eq!(
        separation_step(&mut bodies, |_, _, squeeze| squeeze),
        Separation::Step(256, 0)
    );
    assert_eq!(
        separation_step(&mut bodies, |_, _, _| false),
        Separation::Blocked
    );
    assert_eq!(
        separation_step(&mut Vec::new(), |_, _, _| panic!()),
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

#[test]
fn a_mixed_stack_scores_each_distinct_body_once_without_changing_depth() {
    let mut raw = Vec::new();
    for _ in 0..24 {
        raw.extend([(0, 0, 385), (30, -40, 480), (0, 0, 960), (0, 0, 385)]);
    }
    let mut lower: Vec<_> = raw.iter().map(|&(x, y, r)| Lower::new(x, y, r)).collect();
    scoring::group(&mut lower);
    let compact = &lower;
    assert_eq!(compact.len(), 3);
    for x in (-512..=512).step_by(16) {
        for y in (-512..=512).step_by(16) {
            let exact = raw
                .iter()
                .map(|&(ox, oy, r)| {
                    let dx = i64::from(ox - x);
                    let dy = i64::from(oy - y);
                    (i64::from(r) - (dx * dx + dy * dy).isqrt()).max(0)
                })
                .sum::<i64>() as u32;
            for limit in [1, 200, 8_000, u32::MAX] {
                assert_eq!(
                    scoring::burial(compact, x, y, limit).min(limit),
                    exact.min(limit)
                );
            }
        }
    }
}

#[test]
fn a_boxed_step_checks_each_tile_once_even_on_the_squeeze_pass() {
    // At a tile corner the 96 candidates land on four distinct tiles.
    let mut tiles = StepTiles::default();
    let from = TileCoord::new(0, 0);
    let mut checks = 0;
    let mut tries = 0;
    let result = separation_step(&mut vec![Lower::new(0, 0, 960)], |x, y, _| {
        tries += 1;
        let to = WorldPosition::new(x, y).tile_floor();
        tiles.allows(from, to, || {
            checks += 1;
            false
        })
    });
    assert_eq!(result, Separation::Blocked);
    assert_eq!((tries, checks), (192, 4));
}

#[test]
fn a_wrapping_idle_window_visits_the_same_bodies_in_order_without_copying_the_cell() {
    let tile = TileCoord::new(54, 72);
    let mut idle = IdleSpacing::default();
    for n in 0..103 {
        idle.insert(EntityId(n), tile);
    }
    let mut ids = Vec::new();
    assert!(!idle.visit_nearby(tile, 99, |id| ids.push(id)));
    assert_eq!(
        ids,
        (99..103).chain(0..92).map(EntityId).collect::<Vec<_>>()
    );
}

#[test]
fn the_census_tells_a_blocked_body_from_one_that_steps() {
    use aoe_core::{PlayerId, WorldConfig};
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    let at = WorldPosition::from_tile_center(TileCoord::new(50, 50)).unwrap();
    w.spawn_villager(PlayerId(0), at).unwrap();
    let higher = w.spawn_villager(PlayerId(0), at).unwrap();
    let around = || (49..=51).flat_map(|y| (49..=51).map(move |x| TileCoord::new(x, y)));
    w.economy.blocked_tiles.extend(around());
    w.tick.0 = u64::from(higher.0) % 4;
    w.advance_spacing(&mut Vec::new());
    let blocked = w.counters();
    assert_eq!(blocked["spacing_turns_blocked"], 1);
    assert!(blocked["spacing_tries_blocked"] > 1);
    assert_eq!(blocked["spacing_turns_stepped"], 0);
    for tile in around() {
        w.economy.blocked_tiles.remove(&tile);
    }
    w.tick.0 += 4;
    w.advance_spacing(&mut Vec::new());
    let stepped = w.counters();
    assert_eq!(stepped["spacing_turns_blocked"], 1);
    assert_eq!(stepped["spacing_turns_stepped"], 1);
    assert_eq!(stepped["spacing_rounds"], 2);
}

#[test]
fn overlapped_units_are_counted_by_whether_they_march() {
    use aoe_core::{PlayerId, WorldConfig};
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 50)).unwrap();
    for x in [50, 50, 60] {
        w.spawn_villager(PlayerId(0), at(x)).unwrap();
    }
    assert_eq!(w.overlapped_units(), [(2, 3), (0, 0)]);
    let marching = w.spawn_villager(PlayerId(0), at(60)).unwrap();
    w.issue_move(marching, at(80)).unwrap();
    assert_eq!(w.overlapped_units(), [(3, 3), (1, 1)]);
}
