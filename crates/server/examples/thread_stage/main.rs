//! Short paired comparison on a private nightly stage. One process per side
//! and width, since a global pool keeps its size for the process lifetime.
mod counters;

use aoe_server::{HeadlessMatch, HeadlessPlan};
use aoe_simulation::{StageList, parallel_dispatch};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const HOME: &str = ".cache/thread-stage";
const WARM: usize = 32;
// Include at least one scripted camera move, whatever the settling offset.
const COUNT: usize = 32;

#[derive(Deserialize)]
struct Stage {
    package_hash: String,
    commit: String,
    tick: u64,
    list: StageList,
}

fn main() -> Result<()> {
    let dir = Path::new(HOME);
    let mut args = std::env::args().skip(1);
    let ticks = args.next().map(|n| n.parse()).transpose()?.unwrap_or(160);
    if ticks == 0 {
        return Err("give a positive number of timed ticks".into());
    }
    if let Some(width) = args.next() {
        let mut counters = counters::Counters::open();
        let width = width.parse::<usize>()?;
        rayon::ThreadPoolBuilder::new()
            .num_threads(width)
            .thread_name(|i| format!("rayon-{i}"))
            .build_global()?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(width.max(2))
            .enable_all()
            .build()?;
        let result = runtime.block_on(play(dir, ticks, &mut counters))?;
        return Ok(fs::write(
            dir.join("child.json"),
            serde_json::to_vec(&result)?,
        )?);
    }
    compare(dir, ticks, std::env::current_exe()?)
}

fn compare(dir: &Path, ticks: usize, after: PathBuf) -> Result<()> {
    let mut reference: Option<Value> = None;
    let mut differences = Vec::new();
    let before = dir.join("before");
    let mut sides = [("before", before), ("after", after)];
    // Alternate which revision goes first. Always run the two members of a
    // pair next to one another, never competing for the same cores.
    for width in [12, 1, 4, 2] {
        for (side, executable) in &sides {
            let path = dir.join("child.json");
            if path.exists() {
                fs::remove_file(&path)?;
            }
            eprintln!("{side} {width} workers: starting");
            let status = Command::new(executable)
                .arg(ticks.to_string())
                .arg(width.to_string())
                .status()?;
            if !status.success() {
                return Err(format!("{side} {width} workers: {status}").into());
            }
            let mut row: Value = serde_json::from_slice(&fs::read(&path)?)?;
            if let Some(first) = &reference {
                for field in ["hashes", "delivery", "orders", "wire_violations"] {
                    let (expected, actual) = (&first[field], &row[field]);
                    if expected != actual {
                        if !expected.is_array() {
                            differences.push(format!("{side} {width} workers: {field} differ"));
                            continue;
                        }
                        let same = expected
                            .as_array()
                            .into_iter()
                            .flatten()
                            .zip(actual.as_array().into_iter().flatten())
                            .take_while(|(a, b)| a == b)
                            .count();
                        differences.push(format!(
                            "{side} {width} workers: {field} differ after {same} entries"
                        ));
                    }
                }
            } else {
                reference = Some(row.clone());
            }
            row["orders"] = Value::Null;
            fs::write(
                dir.join(format!("{side}-{width}.json")),
                serde_json::to_vec_pretty(&row)?,
            )?;
            eprintln!("{side} {width} workers: {}", row["per_tick"]);
        }
        sides.reverse();
    }
    if !differences.is_empty() {
        return Err(differences.join("\n").into());
    }
    eprintln!("All eight runs agree on checkpoints, orders and delivery.");
    Ok(())
}

async fn play(dir: &Path, ticks: usize, counters: &mut counters::Counters) -> Result<Value> {
    let stage: Stage = serde_json::from_slice(&fs::read(dir.join("late.json"))?)?;
    let plan = HeadlessPlan {
        package_directory: dir.join("map"),
        map_hash: stage.package_hash,
        seats: stage.list.players.len(),
        seed: 1,
        late_game_percent: None,
        record_orders: true,
        human: true,
        civilisations: None,
    };
    let (game, applied) = HeadlessMatch::from_stage(&plan, &stage.list).await?;
    if applied.units_placed == 0 {
        return Err("the list placed no units".into());
    }
    let mut hashes = Vec::new();
    let mut previous = game.gameplay().inspect_scale_world(|w| w.tick().0).await;
    let mut delivery = Vec::new();
    let mut times = Vec::with_capacity(ticks);
    let mut cpu = Some(0);
    let mut instructions = Some(0);
    let mut units = 0_u64;
    let mut phases = Default::default();
    let mut scheduling = counters::Scheduling::default();
    let mut sites = Default::default();
    let mut work = None;
    for n in 0..WARM + ticks + COUNT {
        let measured = (WARM..WARM + ticks).contains(&n);
        if n == WARM {
            game.take_phase_totals();
            scheduling = counters::scheduling();
        }
        if n == WARM + ticks {
            phases = game.take_phase_totals();
            counters::start_work();
            parallel_dispatch::start();
        }
        let count = counters.instructions();
        let start = counters::cpu_ns();
        let clock = Instant::now();
        let written = if n >= WARM + ticks {
            Some(game.tick_with_writer().await?)
        } else {
            game.tick().await?;
            None
        };
        let micros = clock.elapsed().as_micros() as u64;
        if measured {
            cpu = accumulate(cpu, start, counters::cpu_ns());
            instructions = accumulate(instructions, count, counters.instructions());
            times.push(micros);
            if n + 1 == WARM + ticks {
                scheduling = scheduling.difference();
            }
        }
        if n + 1 == WARM + ticks + COUNT {
            sites = parallel_dispatch::finish();
            work = counters::serial_work();
        }
        game.take_viewer_micros();
        let (sent, digest) = match written {
            Some(sent) => sent,
            None => game.take_checked_delivery().await?,
        };
        delivery.push((sent.messages, sent.bytes, digest));
        let checkpoint = n + 1 == WARM || n + 1 == WARM + ticks || n + 1 == WARM + ticks + COUNT;
        let actual = game
            .gameplay()
            .inspect_scale_world(|world| {
                if measured {
                    units += world.unit_count() as u64;
                }
                if checkpoint {
                    hashes.push((world.tick().0, world.canonical_hash()));
                }
                world.tick().0
            })
            .await;
        if actual != previous + 1 {
            return Err(format!("expected a tick after {previous}, got {actual}").into());
        }
        previous = actual;
    }
    if units == 0 || !delivery[WARM..WARM + ticks].iter().any(|sent| sent.1 > 0) {
        return Err("measured no live units or no view traffic".into());
    }
    let orders = game.order_log();
    let n = ticks as f64;
    let mut sorted = times.clone();
    sorted.sort_unstable();
    Ok(json!({
        "source": [stage.commit, plan.map_hash],
        "source_tick": stage.tick, "placed": applied.units_placed, "skipped": applied.units_skipped,
        "workers": rayon::current_num_threads(), "timed": ticks, "settle": WARM, "census": COUNT,
        "per_tick": {
            "mean_us": times.iter().sum::<u64>() as f64 / n,
            "median_us": sorted[ticks / 2], "p95_us": sorted[(ticks * 95).div_ceil(100) - 1],
            "cpu_us": cpu.map(|v| v as f64 / n / 1e3),
            "instructions": instructions.map(|v| v as f64 / n),
            "instructions_per_unit": instructions.map(|v| v as f64 / units as f64),
        },
        "hand_off": game.gameplay().take_worker_handoffs(),
        "timed_us": times, "phases_us": phases, "dispatch": sites, "serial_work": work,
        "switches": scheduling.switches, "run_ns": scheduling.run_ns,
        "available_parallelism": std::thread::available_parallelism().ok(),
        "delivery": delivery, "wire_violations": game.wire_violations(),
        "hashes": hashes, "order_count": orders.len(), "orders": orders,
    }))
}

fn accumulate(sum: Option<u64>, start: Option<u64>, end: Option<u64>) -> Option<u64> {
    sum?.checked_add(end?.checked_sub(start?)?)
}
