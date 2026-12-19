//! Attribute sample_waste inclusively within one complete minute-boundary
//! tick. Use the same army layout and seed as the movement benchmark.
use aoe_simulation::GameWorld;
use gungraun::prelude::*;
use gungraun::{Callgrind, EntryPoint};
#[path = "../../harness/src/perf_scale/groups_workload.rs"]
mod groups_workload;

fn prepare() -> Result<GameWorld, Box<dyn std::error::Error>> {
    rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .use_current_thread()
        .build_global()?;
    let (mut world, armies) = groups_workload::build(&Default::default())?;
    assert_eq!(armies.spawned, groups_workload::DEFAULT_MOVERS);
    assert_eq!(armies.orders_ok, armies.ids.len() as u32);
    assert!(armies.refused.is_empty());
    for _ in 0..groups_workload::STEADY_WARMUP_TICKS {
        world.advance();
    }
    for _ in world.tick().0..599 {
        world.advance();
    }
    assert_eq!(world.tick().0, 599);
    Ok(world)
}

fn setup() -> GameWorld {
    match prepare() {
        Ok(world) => world,
        Err(error) => {
            eprintln!("Waste benchmark setup failed with {error}");
            std::process::exit(1);
        }
    }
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
fn minute(mut world: GameWorld) -> GameWorld {
    gungraun::client_requests::callgrind::start_instrumentation();
    world.advance();
    gungraun::client_requests::callgrind::stop_instrumentation();
    std::hint::black_box(world)
}

library_benchmark_group!(name = simulation, benchmarks = [minute]);
main!(library_benchmark_groups = simulation);
