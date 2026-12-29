//! Route admission and continuation near sealed ground.
use super::fairness::{FAIR_ROUTE_WORK_RESERVE, beside_ring, sealed_ring_world, tile_position};
use super::*;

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
