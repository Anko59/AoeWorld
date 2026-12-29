// Radius geometry, exact static sweeps and local rejoining intentionally
// change these current pins. Preserve workloads, floors and replay comparisons.
// Radius collision and persistent work reservations, bounded position searches
// and continuous yielding intentionally change this current replay checkpoint.
// Keep the same workload, activity floors and independent replay comparisons.
use super::*;

mod sleep;

#[test]
fn late_game_full_population_replays_identically_on_one_and_four_workers() {
    fn run(threads: usize) -> [u8; 32] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        pool.install(|| {
            let mut world = GameWorld::late_game_workload().unwrap();
            assert_eq!(world.unit_count(), 14_000);
            assert_eq!(world.players().count(), 100);
            for _ in 0..384 {
                world.advance();
            }
            assert!(world.economy.gatherers.len() >= 6_000);
            // Match the instruction kernel's population contract: internal
            // corridor recovery cannot issue an order that releases a member.
            assert_eq!(
                world
                    .units()
                    .filter(|u| world.formation(u.id).is_some())
                    .count(),
                1_200
            );
            assert!(
                world
                    .units()
                    .filter(|u| u.kind != crate::UnitKind::Villager && u.moving)
                    .count()
                    >= 500
            );
            world.canonical_hash()
        })
    }
    // Behaviour may change this replay (AGENTS.md); it must stay deterministic.
    let single = run(1);
    assert_eq!(
        single,
        run(4),
        "late_game_one_and_four_worker_replay_matches"
    );
}

#[test]
fn unwatched_villages_return_and_bank_wood_through_the_timed_window() {
    let mut world = build(8).unwrap();
    // Exclude the watched village and any deliveries during setup.
    let wood = |w: &GameWorld| {
        (1..8)
            .map(|seat| w.player_economy(PlayerId(seat)).unwrap().stockpile.wood)
            .sum::<u32>()
    };
    let initial = wood(&world);
    for _ in 0..384 {
        world.advance();
    }
    let warm = wood(&world);
    assert!(warm > initial);
    for tick in 384..=512 {
        assert!(world.trips_on_return_leg() >= 7, "tick {tick}");
        if tick < 512 {
            world.advance();
        }
    }
    assert!(wood(&world) > warm);
}
