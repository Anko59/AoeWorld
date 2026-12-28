//! The child process: one scenario at one worker count. It starts the match
//! through the server's headless seam, ticks it, lets the recorder read the
//! world after every tick and writes its `Measurement` where the parent asked.
use super::counters::Recorder;
use super::measure::{self, Measurement};
use super::plan::Unwatched;
use super::scenarios::{self, Scenario, Start};
use super::stages::Stored;
use super::staging;
use super::windows::{self, Record};
use super::{BoxError, Plan};
use crate::perf_scale::stats::memory;
use aoe_server::{HeadlessMatch, HeadlessPlan};
use aoe_simulation::GameWorld;
use std::{fs, path::Path, time::Duration, time::Instant};

pub(super) fn run(plan: &Plan, out: &Path) -> Result<(), BoxError> {
    // The tick runs on blocking threads: only the global pool reaches them.
    rayon::ThreadPoolBuilder::new()
        .num_threads(plan.workers)
        .build_global()?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(plan.workers.max(2))
        .enable_all()
        .build()?;
    let scenario = scenarios::find(&plan.scenario)?;
    if let Some(measurement) = runtime.block_on(play(plan, scenario, out))? {
        fs::write(out, serde_json::to_string_pretty(&measurement)? + "\n")?;
    }
    Ok(())
}

/// The stored list of `stage` in the plan's stage directory, refused when it was played on
/// another map than the plan's.
pub(super) fn read_stage(plan: &Plan, stage: &str) -> Result<Stored, BoxError> {
    let path = plan.stage_directory.join(format!("{stage}.json"));
    let text = fs::read_to_string(&path).map_err(|error| {
        format!(
            "game score: no list of the {stage} stage at {} ({error}): `make benchmark-stages` writes one",
            path.display()
        )
    })?;
    let stored: Stored = serde_json::from_str(&text)?;
    if stored.package_hash != plan.map_hash {
        return Err(format!(
            "game score: the {stage} stage was played on map {}, not on {}",
            &stored.package_hash[..12.min(stored.package_hash.len())],
            &plan.map_hash[..12.min(plan.map_hash.len())]
        )
        .into());
    }
    Ok(stored)
}

/// Where the order log of the run written to `out` goes.
pub(super) fn orders_path(out: &Path) -> std::path::PathBuf {
    out.with_extension("orders.txt")
}

/// What is played: a match, with the Rust AI in every seat, or a staged world, which nobody plays
/// but the staging (`staging`): its armies are ordered once, before the first tick.
enum Game {
    Match(Box<HeadlessMatch>),
    Staged {
        world: Box<GameWorld>,
        orders: Vec<String>,
    },
}

impl Game {
    async fn start(plan: &Plan, scenario: &Scenario) -> Result<Self, BoxError> {
        if let Start::Staged(staging) = scenario.start {
            let mut world =
                HeadlessMatch::bare_world(&plan.package_directory, &plan.map_hash).await?;
            let staged = staging::stage(&mut world, staging, plan.seed)?;
            // The engine keeps who hit whom only on request, and never reads it back.
            world.set_damage_observation(true);
            return Ok(Self::Staged {
                world: Box::new(world),
                orders: staged.orders,
            });
        }
        let headless = HeadlessPlan {
            package_directory: plan.package_directory.clone(),
            map_hash: plan.map_hash.clone(),
            seats: plan.seats,
            seed: plan.seed,
            late_game_percent: scenario.late_percent(plan.late_percent),
            record_orders: plan.record_orders,
            // Seat 0 is the scripted person: what a browser costs the server is measured.
            human: true,
        };
        if let (Start::Stage(_), Some(path)) = (scenario.start, &plan.snapshot_in) {
            let game =
                HeadlessMatch::from_snapshot(&headless, &fs::read(path)?, None, None).await?;
            eprintln!("game score: restored the snapshot {}", path.display());
            return Ok(Self::Match(Box::new(game)));
        }
        if let Start::Stage(stage) = scenario.start {
            let stored = read_stage(plan, stage)?;
            let (game, applied) = HeadlessMatch::from_stage(&headless, &stored.list).await?;
            // A unit sheltered in a building, or on ground that closed, finds no room.
            eprintln!(
                "game score: laid the {stage} stage of {} (tick {}, commit {}): {} used trees and mines, {} buildings and {} units placed ({} moved to the nearest free tile), {} and {} skipped",
                stored.place,
                stored.tick,
                &stored.commit[..12.min(stored.commit.len())],
                applied.resources_placed,
                applied.buildings_placed,
                applied.units_placed,
                applied.units_moved,
                applied.buildings_skipped,
                applied.units_skipped
            );
            return Ok(Self::Match(Box::new(game)));
        }
        let game = HeadlessMatch::start(&headless).await?;
        if let Start::Scouts { per_seat, .. } = scenario.start {
            let scouts = game.gameplay().send_scouts(per_seat).await;
            eprintln!("game score: sent {scouts} scouts to explore");
        }
        Ok(Self::Match(Box::new(game)))
    }

    /// Turns the plan's probe row on (`Unwatched`).
    async fn probe(&mut self, unwatched: Unwatched) {
        let probe = unwatched.probe();
        match self {
            Self::Match(game) => {
                game.gameplay().set_unwatched_probe(probe).await;
                if unwatched == Unwatched::AllWatched {
                    game.watch_all_units().await;
                }
            }
            Self::Staged { world, .. } => world.set_unwatched_probe(probe),
        }
    }

    /// One tick; the hits it landed, as (attacker, target) ids, in a staged world.
    async fn tick(&mut self) -> Result<Vec<(u32, u32)>, BoxError> {
        Ok(match self {
            Self::Match(game) => {
                game.tick().await?;
                Vec::new()
            }
            Self::Staged { world, .. } => {
                world.advance();
                world
                    .take_damage_observations()
                    .into_iter()
                    .map(|hit| (hit.attacker.0, hit.target.0))
                    .collect()
            }
        })
    }

    async fn look<R>(&self, read: impl FnOnce(&GameWorld) -> R) -> R {
        match self {
            Self::Match(game) => game.gameplay().inspect_scale_world(read).await,
            Self::Staged { world, .. } => read(world),
        }
    }

    /// What the scripted person received since the last call, and the fan-out phases the server
    /// spent on its viewers (microseconds: fanout_wait, viewers, frame, session_views, delivery).
    async fn viewer(&self) -> (u64, u64, [u64; 5]) {
        match self {
            Self::Match(game) => {
                let micros = game.take_viewer_micros();
                let delivered = game.take_delivered().await;
                (
                    delivered.messages,
                    delivered.bytes,
                    [
                        micros.fanout_wait,
                        micros.viewers,
                        micros.frame,
                        micros.session_views,
                        micros.delivery,
                    ],
                )
            }
            Self::Staged { .. } => (0, 0, [0; 5]),
        }
    }

    /// The orders the seats gave: the AI's, or those of the staging.
    fn order_log(&self) -> Vec<String> {
        match self {
            Self::Match(game) => game.order_log(),
            Self::Staged { orders, .. } => orders.clone(),
        }
    }

    fn counter_attacks(&self) -> u64 {
        match self {
            Self::Match(game) => game.ai_counter_attacks(),
            Self::Staged { .. } => 0,
        }
    }
}

/// What a play measured; none for a counted play from a snapshot, whose ticks start at the
/// snapshot's and whose only product is Callgrind's count.
async fn play(
    plan: &Plan,
    scenario: &Scenario,
    out: &Path,
) -> Result<Option<Measurement>, BoxError> {
    let started = Instant::now();
    let mut game = Game::start(plan, scenario).await?;
    game.probe(plan.unwatched).await;
    let setup_seconds = started.elapsed().as_secs_f64();
    let tick_hz = game.look(|world| world.config().tick_hz).await;
    let mut recorder = Recorder::new(plan.seats, tick_hz);
    if let Start::Staged(staging) = scenario.start {
        recorder.stage(staging.choke);
    }
    if let Start::Stage(_) = scenario.start {
        let necks = game
            .look(|world| {
                super::choke::MapGround::of(world)
                    .map(|ground| super::choke::neck_lines(&ground))
                    .unwrap_or_default()
            })
            .await;
        eprintln!("game score: watching {} necks of the map", necks.len());
        recorder.watch_necks(&necks);
    }
    let sampled = scenario.sample_ticks(plan.ticks, plan.sample_every);
    let hash_every = plan.hash_every.max(1);
    let mut digests = Vec::new();
    let mut start_tick = 0;
    game.look(|world| {
        start_tick = world.tick().0;
        recorder.start(world);
        digests.push(replay_digest(world, hash_every, plan.ticks));
        print_overlaps(world, 0);
    })
    .await;
    let mut tick_time = Duration::ZERO;
    // Every window of the scenario: a counted play stops after its last slice.
    // From a snapshot, the one slice follows the re-settle that ends it.
    let from_ticks: Vec<u64> = if plan.snapshot_in.is_some() {
        vec![
            plan.ticks
                .saturating_sub(super::counted::span(plan.count_slice)),
        ]
    } else {
        scenario
            .spans_for(u64::MAX)
            .iter()
            .map(|span| span.from)
            .collect()
    };
    let stretches = stretches(&from_ticks, plan.ticks);
    let mut slices = super::counted::Slices::new(from_ticks, plan.count_slice, plan.ticks);
    let snapshot_ticks = if plan.snapshot_out {
        super::counted::counted_starts(
            scenario
                .spans_for(plan.ticks)
                .iter()
                .map(|span| (span.id, span.from)),
        )
    } else {
        Default::default()
    };
    for n in 1..=plan.ticks {
        if slices.opens(n) {
            let units = game.look(|world| world.unit_count() as u64).await;
            fs::write(super::counted::units_file(out), units.to_string())?;
        }
        slices.before(n);
        let begun = Instant::now();
        let hits = game.tick().await?;
        let spent = begun.elapsed();
        slices.after(n);
        if snapshot_ticks.contains(&n)
            && let Game::Match(game) = &game
        {
            let path = super::counted::snapshot_file(out, n);
            fs::write(&path, game.snapshot_bytes().await?)?;
            eprintln!("game score: wrote the snapshot {}", path.display());
        }
        tick_time += spent;
        recorder.blows(hits);
        let hash = n % hash_every == 0 || n == plan.ticks;
        let sample = sampled.contains(&n);
        let counter_attacks = if sample { game.counter_attacks() } else { 0 };
        let digest = game
            .look(|world| {
                recorder.tick(world, spent);
                if sample {
                    recorder.sample(world, counter_attacks);
                }
                hash.then(|| replay_digest(world, hash_every, plan.ticks - n))
            })
            .await;
        digests.extend(digest);
        // Outside the timed tick: a socket encodes on its own task.
        let (messages, bytes, micros) = game.viewer().await;
        recorder.viewer(messages, bytes, micros);
        if let (Game::Match(game), Some(&(from, _))) =
            (&game, stretches.iter().find(|(_, to)| *to == n))
        {
            print_phases(
                &game.take_phase_totals(),
                &game.take_longest_parts(),
                from,
                n,
            );
            game.gameplay()
                .inspect_scale_world(|world| print_overlaps(world, n))
                .await;
        }
        if n % 500 == 0 {
            eprintln!(
                "game score: {} {} workers, tick {n} of {}, {:.1} ms per tick so far",
                scenario.id,
                plan.workers,
                plan.ticks,
                tick_time.as_secs_f64() * 1e3 / n as f64
            );
        }
    }
    if plan.snapshot_in.is_some() {
        return Ok(None);
    }
    let record = Record {
        rows: &recorder.rows,
        samples: &recorder.samples,
        events: &recorder.events,
    };
    let mut windows = windows::windows(record, &scenario.spans_for(plan.ticks))?;
    if let Start::Stage(stage) = scenario.start {
        for window in &windows {
            // Keep each seed together in the job log. The PR table takes a separate
            // median per row, so its peaks and counters can come from different games.
            let s = &window.service;
            let peak = record
                .samples
                .iter()
                .filter(|sample| sample.tick > window.from_tick && sample.tick <= window.to_tick)
                .max_by_key(|sample| sample.wait_p95_ticks);
            let count = |key: &str| s.counters.get(key).copied().unwrap_or_default();
            if let Some(peak) = peak {
                eprintln!(
                    "game score: {stage}/{} seed {}: {} hits, {} kills, {} seats taken, {} traded, \
                     {} truces. Route p95 {} at tick {} ({} waiting, {}). Failed work by caller: {:?}",
                    window.id,
                    plan.seed,
                    s.fights.hits,
                    s.fights.kills,
                    count("domains_captured"),
                    count("domains_traded"),
                    count("truces_started"),
                    peak.wait_p95_ticks,
                    peak.tick,
                    peak.waiting,
                    peak.wait_p95_requester.as_deref().unwrap_or("none"),
                    s.planning.failed_search_work_by_caller
                );
            }
        }
    }
    let mut series = windows::series(record, plan.ticks)?;
    let (order_count, order_log_hash, order_log_file) = if plan.record_orders {
        let lines = game.order_log();
        windows::commands::fill(&mut windows, &mut series, &lines, start_tick);
        let file = orders_path(out);
        fs::write(&file, lines.join("\n") + "\n")?;
        let hash = blake3::hash(lines.join("\n").as_bytes())
            .to_hex()
            .to_string();
        (Some(lines.len() as u64), Some(hash), Some(file))
    } else {
        (None, None, None)
    };
    let tick_seconds = tick_time.as_secs_f64();
    let milliseconds: Vec<f64> = recorder
        .rows
        .iter()
        .map(|row| row.nanos as f64 / 1e6)
        .collect();
    Ok(Some(Measurement {
        scenario: scenario.id.to_owned(),
        workers: plan.workers,
        ticks: plan.ticks,
        seats: plan.seats,
        setup_seconds,
        tick_seconds,
        native_seconds: started.elapsed().as_secs_f64(),
        ticks_per_second: plan.ticks as f64 / tick_seconds.max(1e-9),
        slowest_tick: slowest_tick(&milliseconds),
        peak_memory_mib: memory()["peak_rss_mib"].as_u64().unwrap_or(0),
        windows,
        series,
        digests,
        order_count,
        order_log_hash,
        order_log_file,
    }))
}

fn replay_digest(world: &GameWorld, hash_every: u64, ticks_left: u64) -> measure::Digest {
    let mut digest = measure::digest(world, hash_every == 1);
    // At the normal ten-tick sample spacing, this covers the whole gap
    // preceding the suspect tick while bounding the diagnostic output.
    if hash_every == 1 && ticks_left <= 16 {
        digest.unit_checkpoints = world.unit_hash_checkpoints();
        digest.route_details = world.unit_route_diagnostics();
    }
    digest
}

/// The position of the longest tick, counting from 1; 0 for no tick.
pub(super) fn slowest_tick(milliseconds: &[f64]) -> u64 {
    milliseconds
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .map_or(0, |(index, _)| index as u64 + 1)
}

/// The ticks whose phases are printed together, `(after, up to)`: a game restored from a list
/// or a snapshot settles first, and those ticks would hide what an ordinary one costs.
fn stretches(windows_from: &[u64], ticks: u64) -> Vec<(u64, u64)> {
    let mut cuts: Vec<u64> = windows_from
        .iter()
        .copied()
        .filter(|&from| from < ticks)
        .chain([0, ticks])
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    cuts.windows(2).map(|cut| (cut[0], cut[1])).collect()
}

/// Microseconds by phase.
type Micros = std::collections::BTreeMap<&'static str, u64>;

/// Where the ticks after `from` up to `to` went, by server phase, milliseconds per tick (largest
/// first): phases nest, so they overlap and do not add up to the tick; one that several workers
/// run at once sums their time; a part also names its longest turn; `ai_seats` is the seats' decisions before the tick.
pub(super) fn print_phases(totals: &Micros, longest: &Micros, from: u64, to: u64) {
    let ticks = to - from;
    eprintln!("phases of ticks {} to {to}:", from + 1);
    let mut phases: Vec<_> = totals.iter().filter(|(_, micros)| **micros > 0).collect();
    phases.sort_by_key(|(name, micros)| (std::cmp::Reverse(**micros), **name));
    for (name, micros) in phases {
        let worst = longest.get(name).map_or(String::new(), |&micros| {
            format!(", {:.2} ms the longest turn", micros as f64 / 1e3)
        });
        eprintln!(
            "phase {name:<24} {:>10.2} ms per tick{worst}",
            *micros as f64 / 1e3 / ticks.max(1) as f64
        );
    }
}

/// How many units stand inside another one at `tick`, counted as in the phase lines beside it: a
/// world laid from a list starts its own count at zero. A stage list keeps no orders: who marched
/// in close order when it was taken stands idle in the same spot once it is laid.
pub(super) fn print_overlaps(world: &GameWorld, tick: u64) {
    let [(standing, all_standing), (marching, all_marching)] = world.overlapped_units();
    eprintln!(
        "overlapped at tick {tick}: {standing} of {all_standing} standing units, {marching} of {all_marching} marching units"
    );
}

#[cfg(test)]
mod tests {
    use super::stretches;

    #[test]
    fn the_settling_ticks_are_printed_apart_from_the_measured_ones() {
        assert_eq!(stretches(&[0, 1_200], 1_800), [(0, 1_200), (1_200, 1_800)]);
        assert_eq!(stretches(&[0], 600), [(0, 600)], "one window: one stretch");
        // A window the play stops before is not cut out.
        assert_eq!(stretches(&[0, 600, 1_800], 1_800), [(0, 600), (600, 1_800)]);
    }
}
