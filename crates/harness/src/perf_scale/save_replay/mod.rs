//! Repeat a fixed save workload with hardware instructions and thread CPU time.
mod counts;
mod orders;
mod progress;
use super::stats::Series;
use aoe_server::{GameplayService, queue_json, replay::Recording, scheduler_json};
use clap::Args;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::PathBuf, process::Command};

#[derive(Args, Debug)]
pub struct Options {
    /// Elapsed world ticks between strategic turns.
    #[arg(long, default_value_t = 24, value_parser = clap::value_parser!(u64).range(1..=120))]
    pub column_ticks: u64,
    /// Map tiles within which a new order uses local route planning.
    #[arg(long, default_value_t = 32, value_parser = clap::value_parser!(u32).range(0..=512))]
    pub approach_tiles: u32,
    /// Reference ticks between placements of unseen AI groups after a diversion.
    #[arg(long, default_value_t = 16, value_parser = clap::value_parser!(u64).range(16..=120))]
    pub diverted_ticks: u64,
    #[arg(long)]
    save: PathBuf,
    #[arg(long)]
    package_directory: PathBuf,
    #[arg(long)]
    recording: PathBuf,
    #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u32).range(1..=10))]
    runs: u32,
    /// Rayon workers. Above 1 the counter sees only the simulation thread's
    /// share, so compare wall time and hashes, not instructions.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=64))]
    workers: u32,
    /// Skip the one-worker parallel census, whose per-task counter reads slow
    /// that run; use it when comparing wall time across worker counts.
    #[arg(long)]
    no_parallel_census: bool,
    /// Empty ticks run after the recording: the in-world managers (Steward,
    /// Vassal, General) keep playing with no recorded commands, so their cost
    /// can be followed past the recorded window. Hashes are not compared there.
    #[arg(long, default_value_t = 0, value_parser = clap::value_parser!(u32).range(0..=72_000))]
    extend_ticks: u32,
    #[arg(long, default_value = ".cache/save-replay/report.json")]
    out: PathBuf,
}
fn git(args: &[&str]) -> String {
    Command::new("git")
        .args(args)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}
fn hex(hash: &[u8; 32]) -> String {
    hash.iter().map(|b| format!("{b:02x}")).collect()
}
fn once(
    options: &Options,
    recording: &Recording,
    counting: aoe_server::replay::ReplayCounting,
) -> Result<Value, String> {
    let begin = std::time::Instant::now();
    let (service, restored) = GameplayService::from_saved_replay(
        &options.save,
        &options.package_directory,
        recording.tick_hz,
    )?;
    eprintln!("Replay restore {:.3}s", begin.elapsed().as_secs_f64());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime.block_on(async {
        service.set_replay_march(options.column_ticks, options.approach_tiles).await;
        if options.diverted_ticks != 16 {
            service.set_ride_interval(options.diverted_ticks).await;
        }
        let initial = service.inspect_scale_world(|w| w.canonical_hash()).await;
        let mut progress = progress::Progress::default();
        service.inspect_scale_world(|w| progress.sample(w)).await;
        let mut divergence = (initial != recording.initial_hash).then(|| recording.ticks[0].tick);
        let mut total = Vec::<u64>::new();
        let mut cpu = Series::default();
        let mut wall = Series::default();
        let mut phases_cpu = BTreeMap::<&str, Series>::new();
        let mut phases = BTreeMap::<&str, Vec<u64>>::new();
        let mut phases_parallel = BTreeMap::<&str, u64>::new();
        let mut sites = BTreeMap::<String, aoe_simulation::parallel_meter::Site>::new();
        let mut hashes = Vec::new();
        let mut raw = Vec::new();
        let mut commands = 0;
        let mut navigation_calls = BTreeMap::<String, u64>::new();
        let mut kinds = BTreeMap::<String, (u64, u64)>::new();
        let mut refused = Vec::new();
        let mut census = [0u64; 8];
        let kills = |w: &aoe_simulation::GameWorld| w.players().map(|p| w.player_combat_totals(p.player)).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        let first_kills = service.inspect_scale_world(|w| kills(w)).await;
        let economy = |w: &aoe_simulation::GameWorld| {
            let mut stock = [0u64;4];
            let mut population = 0u64;
            for p in w.players() {
                let b=p.stockpile;
                population+=u64::from(p.population_used);
                for (x,y) in stock.iter_mut().zip([b.food,b.wood,b.gold,b.stone]) { *x+=u64::from(y); }
            }
            json!({"tick":w.tick().0,"stock_food_wood_gold_stone":stock, "population":population,
                "delivered": w.players().map(|p| w.recent_deliveries(p.player).iter().sum::<u64>()).sum::<u64>(),
                "census":w.state_census()})
        };
        let first_economy = service.inspect_scale_world(|w| economy(w)).await;
        let first_counters = service.inspect_scale_world(|w| w.counters()).await;
        let mut fight = [0u64; 17];
        let mut timing_commands = BTreeMap::<String, (u64, u64)>::new();
        let mut queue_series = Vec::new();
        let last = recording.ticks.last().ok_or("empty replay")?;
        let extended: Vec<_> = (1..=u64::from(options.extend_ticks))
            .map(|n| aoe_server::replay::RecordedTick { tick: last.tick + n, commands: Vec::new(), views: last.views.clone(), hash: [0; 32] })
            .collect();
        let recorded = recording.ticks.len();
        for (index, tick) in recording.ticks.iter().chain(&extended).enumerate() {
            commands += tick.commands.len();
            let hash = service.replay_step(tick, counting, &mut |timing| {
                total.push(timing.instructions);
                timing_commands = timing.commands.clone();
                refused.extend(timing.refused.iter().cloned());
                cpu.push_ms(timing.cpu_ns.into());
                wall.push_ms(timing.wall_ns.into());
                for (name, nanos) in &timing.phases_cpu_ns { phases_cpu.entry(name).or_default().push_ms((*nanos).into()); }
                for (name, count) in &timing.phases_instructions { phases.entry(name).or_default().push(*count); }
                for (name, count) in &timing.phases_parallel_instructions { *phases_parallel.entry(name).or_default() += *count; }
                for (site, row) in &timing.parallel_sites {
                    let total = sites.entry(site.clone()).or_default();
                    total.calls += row.calls; total.below_threshold += row.below_threshold; total.items += row.items;
                    total.instructions += row.instructions; total.largest_task += row.largest_task;
                }
                for (path, calls) in &timing.navigation_calls { *navigation_calls.entry(path.clone()).or_default() += *calls; }
                raw.push(json!({"tick": tick.tick, "instructions": timing.instructions, "phases_instructions": timing.phases_instructions, "cpu_ns": timing.cpu_ns, "wall_ns": timing.wall_ns, "phases_cpu_ns": timing.phases_cpu_ns, "navigation_calls": timing.navigation_calls}));
            }).await.map_err(|e| e.to_string())?;
            for (name, (count, instructions)) in &timing_commands {
                let row = kinds.entry(name.clone()).or_default();
                row.0 += count;
                row.1 += instructions;
            }
            timing_commands.clear();
            let movers = service.inspect_scale_world(|w| { progress.sample(w); let c = w.combat_stats(); fight[0] += u64::from(c.attackers); fight[1] += u64::from(c.hits); fight[2] += u64::from(c.attack_searches); fight[3] += u64::from(c.first_hits); fight[4] += c.first_hit_wait_ticks; fight[5] += u64::from(c.acquisition_turns); fight[6] += u64::from(c.acquisition_looks); fight[7] += u64::from(c.attackers_waiting); fight[8] += u64::from(c.turns_idle); fight[9] += u64::from(c.turns_march_awake); fight[10] += u64::from(c.turns_march_slept); fight[11] += u64::from(c.turns_busy); fight[12] += u64::from(c.roaming_rehomed); for k in 0..3 { fight[13 + k] += u64::from(c.roaming_woken[k]); } fight[16] += c.combat_visits(); w.order_mover_census() }).await;
            for (total, now) in census.iter_mut().zip(movers) { *total += now; }
            if index < recorded && hash != tick.hash && divergence.is_none() { divergence = Some(tick.tick + 1); }
            hashes.push(json!({"tick": tick.tick + 1, "hash": hex(&hash)}));
            // The queue every 100 ticks: one end-of-window snapshot is too
            // noisy to compare scheduler changes by.
            if (index + 1) % 100 == 0 {
                queue_series.push(service.inspect_scale_world(|w| {
                    let mut routes = scheduler_json(&w.route_scheduler_stats(), w.tick().0);
                    routes["queue"] = queue_json(&w.route_queue_breakdown(), &[]);
                    routes.as_object_mut().map(|o| o.remove("attribution"));
                    // Work beside the queue: units with a movement goal, and
                    // resources delivered in the last minute (income is not
                    // saved, so it starts empty at the restore).
                    let movers = w.order_mover_census().iter().sum::<u64>();
                    let waiting = w.order_waiting_census().iter().sum::<u64>();
                    routes["movers"] = json!(movers);
                    routes["waiting"] = json!(waiting);
                    routes["waiting_share"] = json!(waiting as f64 / movers.max(1) as f64);
                    let census = w.state_census();
                    routes["census"] = json!(census);
                    // Cumulative since the restore: buckets are differences.
                    routes["tick"] = json!(w.tick().0);
                    routes["steward_demand"] = json!(w.order_demand()[aoe_simulation::OrderIssuer::Steward as usize]);
                    routes["vassal_demand"] = json!(w.order_demand()[aoe_simulation::OrderIssuer::Vassal as usize]);
                    routes["delivered_last_minute"] = json!(w.players().map(|p| w.recent_deliveries(p.player).iter().sum::<u64>()).sum::<u64>());
                    routes["delivered_per_villager_minute"] = json!(
                        routes["delivered_last_minute"].as_u64().unwrap_or(0) as f64
                            / census.villagers.max(1) as f64
                    );
                    routes
                }).await);
            }
        }
        // Include zeros for phases absent from individual ticks in percentile summaries.
        let all_ticks = recorded + extended.len();
        for series in phases.values_mut() { series.resize(all_ticks, 0); }
        let phase_summary: BTreeMap<_, _> = phases.iter().map(|(name, series)| (*name, counts::summary(series))).collect();
        let phases_cpu_summary: BTreeMap<_, _> = phases_cpu.iter().map(|(name, series)| (*name, series.summary())).collect();
        let ticks = all_ticks as f64;
        let parallel_phase_mean: BTreeMap<_, _> = phases_parallel.iter().map(|(name, total)| (*name, *total as f64 / ticks)).collect();
        let parallel_sites: BTreeMap<_, _> = sites.iter().map(|(site, row)| (site.clone(), json!({"calls_per_tick": row.calls as f64 / ticks, "below_threshold_per_tick": row.below_threshold as f64 / ticks, "items_per_tick": row.items as f64 / ticks, "instructions_per_tick": row.instructions as f64 / ticks, "largest_task_instructions_per_tick": row.largest_task as f64 / ticks}))).collect();
        let attribution = service.inspect_scale_world(|w| orders::report(w, &kinds, &census, all_ticks)).await;
        // Route-scheduler state at the end of the window, read off-tick like
        // the mover census: the same counters the live probe reports, on a
        // window that repeats. No human seat sends orders in this recording.
        let routes = service
            .inspect_scale_world(|w| {
                let mut routes = scheduler_json(&w.route_scheduler_stats(), w.tick().0);
                routes["queue"] = queue_json(&w.route_queue_breakdown(), &[]);
                routes
            })
            .await;
        let last_economy = service.inspect_scale_world(|w| economy(w)).await;
        let last_kills = service.inspect_scale_world(|w| kills(w)).await;
        // Every engine counter's growth over the replay (`GameWorld::counters`): a counter
        // added to the game reaches this report with no harness edit.
        let counters: BTreeMap<String, u64> = service
            .inspect_scale_world(|w| w.counters())
            .await
            .into_iter()
            .map(|(name, total)| {
                let before = first_counters.get(&name).copied().unwrap_or(0);
                (name, total.saturating_sub(before))
            })
            .collect();
        let combat_quality = json!({"attacker_ticks": fight[0], "hits": fight[1], "attack_searches": fight[2], "first_hits": fight[3], "acquisition_turns": fight[5], "acquisition_looks": fight[6], "attackers_waiting": fight[7], "turns_idle": fight[8], "turns_march_awake": fight[9], "turns_march_slept": fight[10], "turns_busy": fight[11], "roaming_rehomed": fight[12], "roaming_woken_alarm": fight[13], "roaming_woken_sight": fight[14], "roaming_woken_event": fight[15], "combat_visits": fight[16], "first_hit_wait_ticks_mean": fight[4] as f64 / fight[3].max(1) as f64, "kills_in_window": last_kills.0 - first_kills.0, "losses_in_window": last_kills.1 - first_kills.1});
        Ok(json!({ "combat_quality": combat_quality, "parallel_phase_instructions_mean": parallel_phase_mean, "parallel_sites": parallel_sites, "order_attribution": attribution, "refused_commands": refused, "initial_hash": hex(&initial), "total_cpu_ms_per_tick": cpu.summary(), "total_wall_ms_per_tick": wall.summary(), "phases_cpu_ms": phases_cpu_summary, "total_instructions_per_tick": counts::summary(&total), "phases_instructions": phase_summary,
            "first_divergence_tick": divergence, "final_hash": hashes.last().ok_or("empty replay")?["hash"],
            "load_counters": first_counters, "movement_progress": progress.summary(last.tick + extended.len() as u64 + 1), "counters": counters,
            "navigation_calls": navigation_calls, "routes": routes, "queue_series": queue_series,
            "hashes": hashes, "raw": raw, "economy": [first_economy, last_economy], "commands": commands, "restore": format!("{restored:?}") }))
    })
}
fn spread(runs: &[Value], series: &str, mean: &str) -> Result<f64, String> {
    let means: Vec<f64> = runs
        .iter()
        .map(|r| r[series][mean].as_f64().ok_or("missing replay mean"))
        .collect::<Result<_, _>>()?;
    let low = means.iter().copied().fold(f64::INFINITY, f64::min);
    let high = means.iter().copied().fold(0.0, f64::max);
    Ok((high - low) / (means.iter().sum::<f64>() / means.len() as f64) * 100.0)
}
pub fn run(options: Options) -> Result<(), Box<dyn std::error::Error>> {
    let recording = Recording::read(&options.recording).map_err(|e| e.to_string())?;
    // One worker executes both the tick and all Rayon proposals on its own thread.
    // The user-only per-thread PMU counter includes all simulation instruction work.
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(options.workers as usize)
        .build()?;
    aoe_simulation::parallel_meter::suppress(options.no_parallel_census);
    // A host without a hardware counter (after a reboot `perf_event_paranoid` may be 4) still
    // replays: hashes, CPU and wall time, route numbers. Its instruction counts are zero, and it
    // says so; `make game-score` counts instructions with Callgrind instead.
    let counted = aoe_server::replay::instruction_counter();
    if let Err(reason) = &counted {
        eprintln!(
            "save-replay: instructions not counted ({reason}); the replay plays on with CPU and \
             wall time and hashes. For instruction counts without a hardware counter, use \
             make game-score (Callgrind)."
        );
    }
    let counting = if counted.is_ok() {
        aoe_server::replay::ReplayCounting::Hardware
    } else {
        aoe_server::replay::ReplayCounting::Uncounted
    };
    let mut runs = Vec::new();
    for index in 0..options.runs {
        let report = pool.install(|| once(&options, &recording, counting))?;
        println!(
            "save-replay run {}: {} instructions/tick; {} CPU ms/tick; {} wall ms/tick; divergence {}; final {}",
            index + 1,
            report["total_instructions_per_tick"]["mean"],
            report["total_cpu_ms_per_tick"]["mean_ms"],
            report["total_wall_ms_per_tick"]["mean_ms"],
            report["first_divergence_tick"],
            report["final_hash"]
        );
        runs.push(report);
    }
    let spread = if counted.is_ok() {
        Some(spread(&runs, "total_instructions_per_tick", "mean")?)
    } else {
        None
    };
    let cpu_spread = self::spread(&runs, "total_cpu_ms_per_tick", "mean_ms")?;
    let repeat_hashes_agree = runs.iter().all(|run| run["hashes"] == runs[0]["hashes"]);
    let report = json!({"diverted_ticks": options.diverted_ticks, "column_ticks": options.column_ticks, "approach_tiles": options.approach_tiles, "revision": git(&["rev-parse", "HEAD"]), "dirty": !git(&["status", "--porcelain"]).is_empty(),
        "cpu_clock": "CLOCK_THREAD_CPUTIME_ID", "counter": "PERF_COUNT_HW_INSTRUCTIONS",
        "instructions_counted": counted.is_ok(), "instructions_not_counted_because": counted.err(), "exclude_kernel": true, "exclude_hv": true,
        "inherit": false, "pinned_counter": true, "multiplexed": false, "rayon_workers": options.workers, "parallel_census": options.workers == 1 && !options.no_parallel_census, "ticks": recording.ticks.len(),
        "source_diff_blake3": blake3::hash(git(&["diff", "HEAD", "--binary"]).as_bytes()).to_hex().to_string(),
        "save_blake3": blake3::hash(&fs::read(&options.save)?).to_hex().to_string(),
        "map_hash": recording.map_hash.map(|h| hex(&h)),
        "repeat_hashes_agree": repeat_hashes_agree,
        "recording_blake3": blake3::hash(&fs::read(&options.recording)?).to_hex().to_string(),
        "spread_percent": spread, "cpu_spread_percent": cpu_spread, "runs": runs,
        "limits": "User-only retired instructions alongside thread CPU time; single worker, inclusive spans overlap. Excludes load, hashing, fanout, AI, save/recording I/O and transport; lazy terrain work remains measured; not live-match or dedicated-hardware qualification."});
    fs::create_dir_all(options.out.parent().ok_or("output needs parent")?)?;
    fs::write(&options.out, serde_json::to_vec_pretty(&report)?)?;
    match spread {
        Some(spread) => println!(
            "spread {spread:.3}% (max-min)/mean; report {}",
            options.out.display()
        ),
        None => println!(
            "instructions not counted on this host; report {}",
            options.out.display()
        ),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
