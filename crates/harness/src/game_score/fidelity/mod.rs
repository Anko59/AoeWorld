//! `fidelity`: what simplified play of land nobody looks at costs in truth (#2578). Moments are
//! cut out of real games, and each is played watched, every unit in full, and unwatched. Several
//! moments and several nudges of each make the runs: a nudge moves everybody by a hair, so two
//! watched runs of one moment show how much chance alone changes. See docs/scale/fidelity.md.
pub(crate) mod bench;
pub(crate) mod captains;
mod draw;
pub(crate) use draw::keep_night;
mod encounters;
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
    /// Private cache of a completed night, including its manifest.
    #[arg(long,conflicts_with_all=["save","stage","whole"])]
    nightly: Option<PathBuf>,
    /// A public tournament stage drawn from the published kit for this night.
    #[arg(long, requires="nightly", conflicts_with_all=["candidate","split"])]
    ranked: Option<PathBuf>,
    /// Build and verify the league map alone, before checking out the engines to compare.
    #[arg(long, requires = "nightly", conflicts_with_all = ["candidate", "list"])]
    prepare_map: bool,
    /// Compare a prebuilt candidate harness to this one, screening and then confirming.
    #[arg(long, requires="nightly", conflicts_with_all=["list","split","holdout"])]
    candidate: Option<PathBuf>,
    #[arg(long, hide = true, requires = "nightly")]
    split: Option<u64>,
    #[arg(long, hide = true, requires = "split")]
    holdout: bool,
    #[arg(skip)]
    night: Option<String>,
    #[arg(skip)]
    plan: String,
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
    #[arg(long, default_value_t = 20)]
    whole_minutes: u64,
    /// The directory that holds the maps of the games. Omitted: the shared home's `packages`.
    #[arg(long)]
    package_directory: Option<PathBuf>,
    /// Only the scenario of this id, or all whose id begins with it and a dash: `m1-300` or `f1`.
    #[arg(long, default_value = "")]
    scenario: String,
    /// Draws per kind for a night, or examples per recipe for local inputs.
    #[arg(long, default_value_t = 5)]
    moments: usize,
    /// Runs of each moment both ways: at least two, or chance cannot be told from a gap.
    #[arg(long, default_value_t = 2)]
    nudges: u64,
    /// Seed for local examples. The nightly draw uses its source date and game number.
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
    /// Write big fights and attacks on towns out whole, each played both ways, to this folder.
    #[arg(long, requires = "nightly", conflicts_with_all = ["candidate", "list"])]
    record: Option<PathBuf>,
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
        println!("Searching {} at minute {}", game.name, game.minute);
        for (scenario, found) in SCENARIOS.iter().zip(&mut found) {
            if scenario.is(&options.scenario) {
                let (count, seed) = (options.moments, options.seed);
                found.push(match scenario.kind {
                    Kind::Passage => passage::moments(&game, directory, count, seed)?,
                    Kind::Uphill => {
                        let found = game.on_map(scenario.kind, directory)?;
                        game.apart(&found, count, seed, |_| true)
                            .into_iter()
                            .map(|f| game.cut(f))
                            .collect()
                    }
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

/// Every run: the first moment of each scenario before any second one, so that a night cut short
/// lacks no scenario, and of those the ones with the most units first.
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
    jobs.sort_by_key(|job| (job.moment, std::cmp::Reverse(units(job))));
    jobs
}

pub fn run(mut options: Options) -> Result<(), BoxError> {
    if options.nudges == 0 || options.moments == 0 || options.whole_minutes == 0 {
        return Err("runs, draws and minutes must be positive".into());
    }
    if options.candidate.is_some() {
        return draw::challenge(&options);
    }
    if options.nightly.is_none()
        && options.save.is_empty()
        && options.stage.is_empty()
        && options.whole.is_empty()
    {
        return Err("fidelity: name a real game: --save, --stage or --whole".into());
    }
    let directory = options
        .package_directory
        .clone()
        .unwrap_or_else(default_packages);
    if let (Some(night), Some(out)) = (&options.nightly, &options.record) {
        return bench::record(&options, night, &directory, out);
    }
    let started = std::time::Instant::now();
    // Keep converted inputs alive through whole-game playback.
    let _copies;
    let moments = if let Some(dir) = &options.nightly {
        if options.prepare_map || matches!(options.scenario.as_str(), "w1" | "whole") {
            draw::prepare_map(dir, &directory)?;
            if options.prepare_map {
                return Ok(());
            }
        }
        let drawn = draw::select(&options, dir, &directory)?;
        options.plan = drawn.fingerprint()?;
        _copies = drawn.copies;
        options.seed = drawn.seed;
        options.night = Some(drawn.night);
        options.whole = drawn.whole;
        println!(
            "Source game {} seed {} sample {}",
            drawn.run, options.seed, options.plan
        );
        drawn.moments
    } else {
        find(&options, &directory)?
    };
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
    if options.nightly.is_some()
        && moments.iter().all(Vec::is_empty)
        && !SCENARIOS
            .iter()
            .any(|s| s.kind == Kind::Whole && s.is(&options.scenario))
    {
        return Err("no matching examples in this night".into());
    }
    let mut runs = play_all(&options, &directory, &moments)?;
    println!("{}", write(&options, &runs, &moments, None)?);
    // Alone, after all others: each takes the whole machine.
    let whole = SCENARIOS.iter().find(|s| s.kind == Kind::Whole);
    let whole = whole.filter(|scenario| scenario.is(&options.scenario));
    if let Some(whole) = whole.filter(|_| !options.whole.is_empty()) {
        let (stages, minutes) = (&options.whole, options.whole_minutes);
        let save = |games: &[Run], told: &[String]| {
            let all = [&runs[..], games].concat();
            write(&options, &all, &moments, Some((whole.kind.group(), told))).map(drop)
        };
        let (nudges, seed) = (options.nudges, options.seed);
        let (games, told) = whole::play_all(stages, &directory, minutes, nudges, seed, save)?;
        runs.extend(games);
        let table = write(&options, &runs, &moments, Some((whole.kind.group(), &told)))?;
        println!("{table}");
    }
    println!("written to {}", options.out.display());
    Ok(())
}

/// The runs of the moments played to the end, `each` runs a moment: the watched and the unwatched
/// ones are compared in pairs, so half a moment would be compared with another one.
fn finished(runs: &[Run], each: usize) -> Vec<Run> {
    let of = |run: &Run| (run.scenario, run.moment);
    let whole = |run: &&Run| runs.iter().filter(|other| of(other) == of(run)).count() == each;
    runs.iter().filter(whole).cloned().collect()
}

/// Writes the files of `runs` and gives the table back; `whole` tells of the whole games, which
/// have no moments.
fn write(
    options: &Options,
    runs: &[Run],
    moments: &[Vec<Moment>],
    whole: Option<(&str, &[String])>,
) -> Result<String, BoxError> {
    let mut rows = match &options.night {
        Some(night) => report::by_kind(runs, moments, night),
        None => report::rows(runs, moments),
    };
    if let Some((id, told)) = whole
        && let Some(row) = rows.iter_mut().find(|row| row.kind == id)
    {
        // The site compares totals by id. Do not mix the nightly short
        // continuations with twenty-minute losses and end stores.
        if options.nightly.is_some() && options.whole_minutes == 2 {
            row.id = "whole-2m";
            row.name = "Whole games (2 minutes)";
        }
        row.moments = told.to_vec();
    }
    let table = report::table(&rows);
    fs::create_dir_all(&options.out)?;
    let file = serde_json::json!({
        "schema": 1,
        "draw": options.plan,
        "seed":options.seed.to_string(),
        "revision": super::revision(),
        "when": crate::ci_report::calendar::iso(now()?),
        "tick_hz": aoe_server::Config::DEFAULT_SIM_HZ,
        "scenarios": rows,
    });
    // Under another name first: whoever stops the runner meanwhile finds a whole file.
    let part = options.out.join("fidelity.part");
    fs::write(&part, serde_json::to_string(&file)? + "\n")?;
    fs::rename(&part, options.out.join("fidelity.json"))?;
    fs::write(options.out.join("table.md"), &table)?;
    // Every run by itself, to fit a formula on (never published).
    fs::write(options.out.join("runs.json"), serde_json::to_string(runs)?)?;
    Ok(table)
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
            let world = play::bare(directory, &moment.map, moment.cut).map_err(told)?;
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
            let mut done = done.lock().map_err(|_| "a run panicked")?;
            done.push(run);
            // After every finished moment: whoever stops the runner keeps what was played.
            let each = 2 * options.nudges as usize;
            let of = |run: &&Run| (run.scenario, run.moment) == (job.scenario, job.moment);
            if done.iter().filter(of).count() == each {
                write(options, &finished(&done, each), moments, None).map_err(told)?;
            }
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
