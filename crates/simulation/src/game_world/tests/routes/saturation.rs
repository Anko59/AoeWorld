//! Route admission and continuation near sealed ground.
use super::fairness::{FAIR_ROUTE_WORK_RESERVE, beside_ring, sealed_ring_world, tile_position};
use super::*;

/// Boxes the tile `(x, y)` in: a walkable tile no route can reach.
fn seal_pocket(world: &mut GameWorld, x: i32, y: i32) {
    for dx in -1..=1 {
        for dy in -1..=1 {
            if dx != 0 || dy != 0 {
                world
                    .economy
                    .blocked_tiles
                    .insert(TileCoord::new(x + dx, y + dy));
            }
        }
    }
}

#[test]
fn an_order_into_sealed_ground_is_refused_when_it_is_issued() {
    let mut world = sealed_ring_world(1_024, 500, 500);
    seal_pocket(&mut world, 300, 300);
    let id = world
        .spawn_unit(PlayerId(1), tile_position(296, 300))
        .expect("unit");
    assert_eq!(
        world.issue_move(id, tile_position(300, 300)),
        Err(GameWorldError::Unreachable)
    );
    assert!(world.route_slots.is_empty());
    // The proof costs a small fraction of the hopeless search it replaces.
    assert!(world.route_metrics.issue_work < 16_384);
}

/// A fast attempt's work allowance is not a proof of disconnection: this
/// short wall has two open ends, but finding either detour takes more work
/// than the issue-time allowance. Retained polling must finish that search.
#[test]
fn a_reachable_near_order_keeps_searching_past_the_fast_allowance() {
    let config = WorldConfig::new(1_024, 1_024, Seed(0)).expect("config");
    let mut world = GameWorld::new(config).expect("flat world");
    // Completed palisade collision, with open ground around both ends.
    for y in 280..=320 {
        world.economy.blocked_tiles.insert(TileCoord::new(200, y));
    }
    let scout = world
        .spawn_kind(PlayerId(0), UnitKind::Scout, tile_position(190, 300))
        .expect("scout");
    world.refill_route_budgets();
    let target = tile_position(210, 300);
    assert_eq!(world.issue_move(scout, target), Ok(true));

    let mut went_around_end = false;
    for _ in 0..2_000 {
        world.advance();
        let tile = world.unit(scout).expect("scout").position.tile_floor();
        assert!(
            tile.x != 200 || !(280..=320).contains(&tile.y),
            "scout crossed the completed palisade at {tile:?}"
        );
        went_around_end |= tile.y < 280 || tile.y > 320;
        if world.movement_order(scout).is_none() {
            break;
        }
    }
    assert_eq!(
        world.movement_failure(scout),
        None,
        "exhausting the fast allowance must retain the reachable search"
    );
    assert_eq!(world.unit(scout).expect("scout").position, target);
    assert!(went_around_end, "scout did not use an open wall end");
    assert_eq!(world.route_accounting_error(), None);
}

/// Unfinished searches keep their tiles in hash tables, whose order depends on
/// how they grew. The world's hash reads them without sorting (#1286), so it
/// must not see that order, nor who computed which block of units.
#[test]
fn a_world_full_of_unfinished_searches_has_one_hash_at_any_worker_count() {
    let play = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .expect("pool");
        pool.install(|| {
            let mut world = sealed_ring_world(512, 250, 250);
            // More units than one block of the hash, so that blocks run in parallel.
            for n in 0..1_200 {
                world
                    .spawn_unit(PlayerId(1), tile_position(20 + n % 60, 20 + n / 60))
                    .expect("bystander");
            }
            for n in 0..24 {
                let unit = world
                    .spawn_unit(PlayerId(1), beside_ring(250, 250, n))
                    .expect("walker");
                world.planning_budget = Some(FAIR_ROUTE_WORK_RESERVE);
                assert_eq!(world.issue_move(unit, tile_position(250, 250)), Ok(true));
            }
            let mut retained = 0;
            let hashes = (0..40)
                .map(|_| {
                    world.advance();
                    let searches = world.units.iter().filter_map(|unit| unit.planner.as_ref());
                    retained = retained.max(
                        searches
                            .map(|planner| planner.peak_retained_entries())
                            .sum::<usize>(),
                    );
                    world.canonical_hash()
                })
                .collect::<Vec<_>>();
            assert!(retained > 500, "only {retained} tiles in searches");
            hashes
        })
    };
    let one = play(1);
    for threads in [2, 5] {
        let first = play(threads).iter().zip(&one).position(|(a, b)| a != b);
        assert_eq!(first, None, "another hash at {threads} workers");
    }
}
