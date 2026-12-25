//! Same 200-army deployment as perf-groups. `movement` counts only tick 201's
//! movement; `stages_steady` and `stages_start` count whole ticks with the
//! cache simulation on, and `make perf-groups-instructions` splits them per
//! stage (`aoe-harness perf-stage-counters`).
use aoe_simulation::{GameWorld, TickPhase};
use gungraun::prelude::*;
use gungraun::{Callgrind, EntryPoint};
use std::hint::black_box;
#[path = "../../harness/src/perf_scale/groups_workload.rs"]
mod groups_workload;

fn deployed() -> GameWorld {
    static POOL: std::sync::Once = std::sync::Once::new();
    POOL.call_once(|| {
        if let Err(error) = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .use_current_thread()
            .build_global()
        {
            eprintln!("group benchmark worker setup failed: {error}");
            std::process::exit(1);
        }
    });
    let (world, armies) = match groups_workload::build(&Default::default()) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("group benchmark workload failed: {error}");
            std::process::exit(1);
        }
    };
    assert_eq!(
        (armies.spawned, armies.orders_ok),
        (groups_workload::DEFAULT_MOVERS, 200)
    );
    assert!(armies.refused.is_empty());
    assert_eq!(armies.ids.len(), 200);
    world
}

fn setup() -> GameWorld {
    let mut world = deployed();
    for _ in 0..groups_workload::STEADY_WARMUP_TICKS {
        world.advance();
    }
    assert_eq!(
        world.units().filter(|u| u.moving).count(),
        groups_workload::DEFAULT_MOVERS as usize
    );
    eprintln!(
        "group movement kernel: tick={}, units={}, hash={:x?}",
        world.tick().0,
        world.unit_count(),
        world.canonical_hash()
    );
    world
}

/// The deployment with its orders just issued: the first tick plans and
/// searches, which the steady tick does not.
fn setup_start() -> GameWorld {
    deployed()
}

fn counted() -> LibraryBenchmarkConfig {
    let mut config = LibraryBenchmarkConfig::default();
    config.tool(
        Callgrind::with_args(["--instr-atstart=no", "--read-inline-info=yes"])
            .entry_point(EntryPoint::None),
    );
    config
}

#[library_benchmark(setup = setup, config = counted())]
fn movement(mut world: GameWorld) -> GameWorld {
    gungraun::client_requests::callgrind::start_instrumentation();
    world.advance_with_probe(&mut |_| true, &mut |phase| {
        if phase == TickPhase::Movement {
            gungraun::client_requests::callgrind::stop_instrumentation();
        }
    });
    black_box(world)
}

// One whole steady tick (201), every phase and the changed-unit collation.
#[library_benchmark(setup = setup, config = counted())]
fn stages_steady(mut world: GameWorld) -> GameWorld {
    gungraun::client_requests::callgrind::start_instrumentation();
    world.advance();
    gungraun::client_requests::callgrind::stop_instrumentation();
    black_box(world)
}

// One whole first tick (1), after the orders.
#[library_benchmark(setup = setup_start, config = counted())]
fn stages_start(mut world: GameWorld) -> GameWorld {
    gungraun::client_requests::callgrind::start_instrumentation();
    world.advance();
    gungraun::client_requests::callgrind::stop_instrumentation();
    black_box(world)
}
/// Piles of idle soldiers stepping apart (#2437): 200 piles of 60 on open ground.
fn crowds(old: u8, spread: i32) -> GameWorld {
    use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig, WorldPosition};
    use aoe_simulation::UnitKind;
    aoe_simulation::OLD_SPACING.store(old, std::sync::atomic::Ordering::Relaxed);
    let _ = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .use_current_thread()
        .build_global();
    let mut world = GameWorld::new(WorldConfig::new(512, 512, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    for pile in 0..200 {
        for n in 0..60 {
            let kind = [UnitKind::Militia, UnitKind::Knight, UnitKind::Archer][n as usize % 3];
            let tile = TileCoord::new(
                20 + pile % 20 * 24 + n % spread,
                20 + pile / 20 * 24 + n / spread % spread,
            );
            let at = WorldPosition::from_tile_center(tile).unwrap();
            world.spawn_kind(PlayerId((pile % 4) as u16), kind, at).unwrap();
        }
    }
    for _ in 0..if spread > 2 { 4 } else { 40 } {
        world.advance();
    }
    world
}

#[library_benchmark(config = counted())]
#[bench::dev_tight(crowds(7, 2))]
#[bench::lookup_tight(crowds(6, 2))]
#[bench::free_tight(crowds(5, 2))]
#[bench::lists_tight(crowds(3, 2))]
#[bench::lookup_lists_tight(crowds(2, 2))]
#[bench::all_tight(crowds(0, 2))]
#[bench::dev_loose(crowds(7, 4))]
#[bench::lookup_loose(crowds(6, 4))]
#[bench::free_loose(crowds(5, 4))]
#[bench::lists_loose(crowds(3, 4))]
#[bench::lookup_lists_loose(crowds(2, 4))]
#[bench::all_loose(crowds(0, 4))]
fn spacing(mut world: GameWorld) -> GameWorld {
    for _ in 0..20 {
        world.advance_with_probe(&mut |_| true, &mut |phase| match phase {
            TickPhase::Movement => {
                gungraun::client_requests::callgrind::start_instrumentation();
            }
            TickPhase::Spacing => {
                gungraun::client_requests::callgrind::stop_instrumentation();
            }
            _ => {}
        });
    }
    let c = world.counters();
    eprintln!(
        "spacing: hash {} turns {} still {} blocked {} stepped {} partial {}",
        world.canonical_hash_hex(),
        c["spacing_turns"],
        c["spacing_still"],
        c["spacing_blocked"],
        c["spacing_stepped"],
        c["spacing_partial"]
    );
    black_box(world)
}
library_benchmark_group!(
    name = simulation,
    benchmarks = [movement, stages_steady, stages_start, spacing]
);
main!(library_benchmark_groups = simulation);
