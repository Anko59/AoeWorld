// Radius geometry, exact static sweeps and local rejoining intentionally
// change these current pins. Preserve workloads, floors and replay comparisons.
// Radius collision and persistent work reservations, bounded position searches
// and continuous yielding intentionally change this current replay checkpoint.
// Keep the same workload, activity floors and independent replay comparisons.
use super::*;
use crate::UnitTask;

mod sleep;

#[test]
fn late_game_workload_keeps_real_jobs_and_full_queues() {
    let mut world = build(2, 1).unwrap();
    let mut reference = build(2, 1).unwrap();
    reference.set_work_sleep(false);
    // Unwatched trips are not exact by design (`gathering::remote`).
    world.set_unwatched_trips(false);
    reference.set_unwatched_trips(false);
    assert_eq!(world.unit_count(), 280);
    assert_eq!(world.players().count(), 2);
    assert!(world.animals().count() >= 16);
    assert_eq!(
        world
            .buildings()
            .filter(|b| b.research_head().is_some())
            .count(),
        2
    );
    assert_eq!(
        world
            .buildings()
            .filter(|b| b.queued_units().next().is_some())
            .count(),
        4
    );
    assert!(
        world
            .buildings()
            .filter(|b| b.queued_units().next().is_some())
            .all(|b| b.production_queue.len() == 5)
    );
    let initial = world.canonical_hash();
    assert_eq!(initial, reference.canonical_hash());
    let stock: u32 = world.players().map(|p| p.stockpile.wood).sum();
    for tick in 1..=384 {
        assert_eq!(
            world.advance(),
            reference.advance(),
            "workload changes at {tick}"
        );
        assert_eq!(
            world.canonical_hash(),
            reference.canonical_hash(),
            "workload hash at {tick}"
        );
    }
    assert!(world.economy.gatherers.len() >= 120);
    // These physical-visit floors qualify the original full-step workload.
    // Sleep must reproduce it every tick without making the same visits.
    assert!(reference.economy.tick_work.training_buildings >= 4);
    assert!(reference.economy.tick_work.research_buildings >= 2);
    assert!(reference.economy.tick_work.spawn_units > 0);
    assert!(world.units().filter(|u| u.moving).count() >= 10);
    assert!(world.units().any(|u| u.task == UnitTask::Gathering));
    assert!(
        world.players().map(|p| p.stockpile.wood).sum::<u32>() > stock,
        "villagers must deposit, not just hold gather orders"
    );
    assert_ne!(world.canonical_hash(), initial);
    assert_eq!(
        world
            .buildings()
            .filter(|b| b.queued_units().next().is_some())
            .count(),
        4
    );
}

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
fn late_game_exercises_exploration_marches_and_backlogged_production() {
    let mut world = build(2, 1).unwrap();
    assert!(!world.fog_disabled());
    for player in world.players() {
        assert_eq!(player.age, crate::Age::Castle);
        assert_ne!(player.researched & Tech::FeudalAge.bit(), 0);
        assert_ne!(player.researched & Tech::CastleAge.bit(), 0);
    }
    assert!(world.units().filter(|u| u.auto_scout).count() >= 2);
    assert!(
        world
            .units()
            .filter(|u| u.kind == crate::UnitKind::Monk)
            .count()
            >= 2
    );
    assert!(world.units().filter(|u| u.kind.is_naval()).count() >= 4);
    assert!(
        world
            .buildings()
            .any(|b| b.kind == BuildingKind::WatchTower)
    );
    for _ in 0..384 {
        world.advance();
    }
    let blocked = world
        .buildings()
        .filter(|b| {
            b.production_queue
                .front()
                .is_some_and(|e| e.progress_ticks == e.total_ticks)
        })
        .count();
    assert!(blocked >= 1, "completed queues must retry occupied exits");
    assert!(world.buildings().any(|b| !b.garrison.is_empty()));
    assert!(world.units().any(|u| world.formation(u.id).is_some()));
    let mut walked = 0;
    for _ in 0..128 {
        world.advance();
        walked += world
            .units()
            .filter(|u| u.moving && u.position != u.previous_position)
            .count();
    }
    assert!(
        walked >= 128 * 40,
        "real displacement, not only outstanding orders: {walked}"
    );
    assert!(world.units().filter(|u| u.auto_scout).count() >= 2);
}

#[test]
fn unwatched_villages_return_and_bank_wood_through_the_timed_window() {
    let mut world = build(8, 1).unwrap();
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
