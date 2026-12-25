//! `fidelity`: what simplified play of land nobody looks at costs in truth (#2578). Moments are
//! cut out of real games, and each is played watched, every unit in full, and unwatched. Several
//! moments and several nudges of each make the runs: a nudge moves everybody by a hair, so two
//! watched runs of one moment show how much chance alone changes. See docs/scale/fidelity.md.
mod games;
mod landing;
mod moments;
mod passage;
mod play;
mod report;
mod scenarios;
mod scene;
mod siege;
#[cfg(test)]
mod tests;
mod towns;
mod whole;

use super::{BoxError, pr::home::default_packages};
use clap::Args;
use moments::Moment;
use play::{Job, Run};
use scenarios::{Kind, SCENARIOS};
use std::{fs, path::PathBuf, sync::Mutex};

#[derive(Args, Debug)]
pub struct Options {
    /// Saves to cut moments from, each with its card beside it. Only figures leave this machine.
    #[arg(long)]
    save: Vec<PathBuf>,
    /// Stage lists of the nightly games to cut moments from, after `--minutes` of play.
    #[arg(long)]
    stage: Vec<PathBuf>,
    /// Minutes of the game that the computer players play a stage list before moments are cut.
    #[arg(long, default_value_t = 5)]
    minutes: u64,
    /// Stage lists from which the computer players play whole games, for `w1`.
    #[arg(long)]
    whole: Vec<PathBuf>,
    /// Minutes of each whole game.
    #[arg(long, default_value_t = 30)]
    whole_minutes: u64,
    /// The directory that holds the maps of the games. Omitted: the shared home's `packages`.
    #[arg(long)]
    package_directory: Option<PathBuf>,
    /// Only the scenario of this id, or all whose id begins with it and a dash: `m1-300` or `f1`.
    #[arg(long, default_value = "")]
    scenario: String,
    /// Moments per scenario, over all games.
    #[arg(long, default_value_t = 5)]
    moments: usize,
    /// Runs of each moment both ways: at least two, or chance cannot be told from a gap.
    #[arg(long, default_value_t = 2)]
    nudges: u64,
    /// Decides between moments that fit equally well.
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Runs played side by side, each on one core with a map of its own.
    #[arg(long, default_value_t = 4)]
    jobs: usize,
    /// Say which moments there are and stop.
    #[arg(long)]
    list: bool,
    #[arg(long, default_value = ".cache/fidelity")]
    out: PathBuf,
}

/// The moments of every scenario asked for, by its number in `SCENARIOS`; the games take turns.
fn find(options: &Options, directory: &std::path::Path) -> Result<Vec<Vec<Moment>>, BoxError> {
    let mut found: Vec<Vec<Vec<Moment>>> = SCENARIOS.iter().map(|_| Vec::new()).collect();
    let saves = options.save.iter().map(|save| games::save(save));
    let stages = options.stage.iter();
    let stages = stages.map(|stage| games::stage(stage, directory, options.minutes, options.seed));
    // One game at a time: a large one takes gigabytes.
    for game in saves.chain(stages) {
        let game = game?;
        for (scenario, found) in SCENARIOS.iter().zip(&mut found) {
            if scenario.is(&options.scenario) {
                let (count, seed) = (options.moments, options.seed);
                found.push(match scenario.kind {
                    Kind::Passage => passage::moments(&game, directory, count, seed)?,
                    kind => game.moments(kind, count, seed),
                });
            }
        }
    }
    Ok(found
        .into_iter()
        .map(|games| {
            let mut games: Vec<_> = games.into_iter().map(Vec::into_iter).collect();
            let turns = (0..options.moments).flat_map(|_| {
                games
                    .iter_mut()
                    .filter_map(Iterator::next)
                    .collect::<Vec<_>>()
            });
            turns.take(options.moments).collect()
        })
        .collect())
}

/// Every run, those with the most units first: they decide how long the whole takes.
fn jobs(moments: &[Vec<Moment>], nudges: u64) -> Vec<Job> {
    let mut jobs = Vec::new();
    for (scenario, found) in moments.iter().enumerate() {
        for moment in 0..found.len() {
            for nudge in 0..nudges {
                jobs.extend([true, false].map(|watched| Job {
                    scenario,
                    moment,
                    nudge,
                    watched,
                }));
            }
        }
    }
    let units = |job: &Job| moments[job.scenario][job.moment].start.units.len();
    jobs.sort_by_key(|job| std::cmp::Reverse(units(job)));
    jobs
}

pub fn run(options: Options) -> Result<(), BoxError> {
    if options.save.is_empty() && options.stage.is_empty() && options.whole.is_empty() {
        return Err("fidelity: name a real game: --save, --stage or --whole".into());
    }
    let directory = options
        .package_directory
        .clone()
        .unwrap_or_else(default_packages);
    let started = std::time::Instant::now();
    let moments = find(&options, &directory)?;
    for (scenario, moments) in SCENARIOS.iter().zip(&moments) {
        println!("{}: {} moments", scenario.id, moments.len());
        for moment in moments {
            println!("  {}", moment.told());
        }
    }
    println!("found after {:.0?}", started.elapsed());
    if options.list {
        return Ok(());
    }
    let mut runs = play_all(&options, &directory, &moments)?;
    // Alone, after all others: each takes the whole machine.
    let whole = SCENARIOS.iter().find(|s| s.kind == Kind::Whole);
    let whole = whole.filter(|scenario| scenario.is(&options.scenario));
    let mut told = Vec::new();
    if whole.is_some() {
        let (stages, minutes) = (&options.whole, options.whole_minutes);
        let games = whole::play_all(stages, &directory, minutes, options.nudges, options.seed)?;
        runs.extend(games.0);
        told = games.1;
    }
    let mut rows = report::rows(&runs, &moments);
    if let Some(row) = rows
        .iter_mut()
        .find(|row| whole.is_some_and(|scenario| scenario.id == row.id))
    {
        row.moments = told;
    }
    let table = report::table(&rows);
    println!("{table}");
    fs::create_dir_all(&options.out)?;
    let file = serde_json::json!({
        "schema": 1,
        "revision": super::revision(),
        "when": crate::ci_report::calendar::iso(now()?),
        "tick_hz": aoe_server::Config::DEFAULT_SIM_HZ,
        "scenarios": rows,
    });
    let path = options.out.join("fidelity.json");
    fs::write(&path, serde_json::to_string(&file)? + "\n")?;
    fs::write(options.out.join("table.md"), table)?;
    // Every run by itself, to fit a formula on (never published).
    fs::write(options.out.join("runs.json"), serde_json::to_string(&runs)?)?;
    println!("written to {}", path.display());
    Ok(())
}

fn play_all(
    options: &Options,
    directory: &std::path::Path,
    moments: &[Vec<Moment>],
) -> Result<Vec<Run>, BoxError> {
    let started = std::time::Instant::now();
    let waiting = Mutex::new(jobs(moments, options.nudges).into_iter());
    let done = Mutex::new(Vec::<Run>::new());
    let next = || waiting.lock().ok()?.next();
    // Errors are told as text: they cross threads.
    let work = || -> Result<(), String> {
        // On a pool of one the engine does all its work on the thread that is counted.
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build();
        let pool = pool.map_err(|error| error.to_string())?;
        while let Some(job) = next() {
            let id = SCENARIOS[job.scenario].id;
            let moment = &moments[job.scenario][job.moment];
            let told = |error: BoxError| format!("{id} {job:?}: {error}");
            let world = play::bare(directory, &moment.map).map_err(told)?;
            let run = pool.install(|| {
                play::play(world, moment, job).map_err(|error| format!("{id} {job:?}: {error}"))
            })?;
            println!(
                "{:>5.0?} {id} moment {} nudge {} {}: {} ticks of {} units in {:.1} s of a core, {} shortcuts, {:?}",
                started.elapsed(),
                job.moment,
                job.nudge,
                if job.watched { "watched" } else { "unwatched" },
                run.ticks,
                run.units,
                run.cpu_ns as f64 / 1e9,
                run.shortcuts,
                run.figures
            );
            done.lock().map_err(|_| "a run panicked")?.push(run);
        }
        Ok(())
    };
    let ended: Vec<Result<(), String>> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..options.jobs.max(1))
            .map(|_| scope.spawn(work))
            .collect();
        threads
            .into_iter()
            .map(|thread| thread.join().unwrap_or(Err("a run panicked".to_owned())))
            .collect()
    });
    for end in ended {
        end?;
    }
    Ok(done.into_inner().map_err(|_| "a run panicked")?)
}

fn now() -> Result<i64, BoxError> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    Ok(i64::try_from(now.as_secs())?)
}
