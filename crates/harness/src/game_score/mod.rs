//! `game-score`: real games on a real map, played by the Rust AI that runs in
//! the server, in process, with no socket and no clock (`HeadlessMatch`), and
//! measured. Each scenario (`scenarios`) names how its match starts, how long
//! it is played and which windows of it are reported; each worker count plays
//! it in a child process of its own (the engine's thread pool is fixed per
//! process), and the runs must agree on every hash and every order. The
//! `counters` read the world after each tick; `windows` turns what they kept
//! into numbers; `report` writes the table and the JSON.
//! See docs/scale/game-score.md.
pub(crate) mod balance;
mod children;
mod choke;
mod counted;
mod counters;
pub(crate) mod fidelity;
mod judge;
mod measure;
mod plan;
mod play;
pub(crate) mod pool;
pub(crate) mod pr;
mod profile;
mod report;
mod scenarios;
pub(crate) mod stages;
mod staging;
#[cfg(test)]
mod tests;
mod windows;

use clap::Args;
use measure::Measurement;
use plan::{Plan, Unwatched};
use report::Played;
use scenarios::Scenario;
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(super) type BoxError = Box<dyn std::error::Error>;

#[derive(Args, Debug, Clone)]
pub struct Options {
    /// The directory that holds the map package (`<hash>.json` and its pages). Omitted: the
    /// `packages` folder of the shared home, beside `aoe-cargo` in the common Git directory,
    /// which every worktree and every container sees (`make game-map` fills it).
    #[arg(long)]
    package_directory: Option<PathBuf>,
    /// The package to play on. Omitted: the only package of the directory.
    #[arg(long)]
    map_hash: Option<String>,
    /// The scenario to play: `natural`, `late`, `march`, `battle`, or a stage of the nightly game:
    /// `stage-early`, `stage-middle`, `stage-late`. Omitted: the pull request set (every scenario
    /// that is one of the map, the stages left out).
    #[arg(long)]
    scenario: Option<String>,
    /// Seats, all played by the Rust AI (the staged scenarios have the seats of their armies).
    #[arg(long, default_value_t = 100)]
    seats: usize,
    /// Ticks played (ten ticks are one game second). Omitted: the scenario's
    /// own length; a window that does not fit in fewer ticks is left out.
    #[arg(long)]
    ticks: Option<u64>,
    /// Seeds the village layout.
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// The scale of the late-game recipe in percent (0 keeps the owner's
    /// shapes). Omitted: the scenario's own.
    #[arg(long)]
    late_percent: Option<u32>,
    /// Worker counts, comma separated, 0 for this machine's cores. Each count
    /// plays the scenario in its own process and every run is compared with
    /// the first, which gives the numbers. Repeating a count compares two
    /// runs at that count.
    #[arg(long, value_delimiter = ',', default_value = "1,0")]
    workers: Vec<usize>,
    /// Hash the world every this many ticks (and at the end). Omitted: the
    /// scenario's own.
    #[arg(long)]
    hash_every: Option<u64>,
    /// Take the census every this many ticks. Omitted: the scenario's own.
    #[arg(long)]
    sample_every: Option<u64>,
    /// Keep no order log: times the run as a live server runs, and leaves the
    /// orders out of the comparison.
    #[arg(long)]
    no_orders: bool,
    /// Play every run at once, each in its own process: all scenarios at all worker counts
    /// (by hand: a pull request plays them in turn). Wall times then include the
    /// load of the others; the numbers of the game do not change.
    #[arg(long)]
    parallel: bool,
    #[arg(long, default_value = ".cache/game-score/game-score.json")]
    out: PathBuf,
    /// The directory of the nightly game's stage lists (`<stage>.json`, written by
    /// `make benchmark-stages`), read by the `stage-…` scenarios.
    #[arg(long, default_value = ".cache/benchmark/stages")]
    stage_directory: PathBuf,
    /// Survey the map for chokes instead of playing it, and write the text to `chokes.txt` beside
    /// `--out` (docs/scale/game-score-chokes.md).
    #[arg(long)]
    survey_chokes: bool,
    /// With `--survey-chokes`: describe the neck at this tile in full, as `x,y` (repeat the flag for
    /// several).
    #[arg(long, value_parser = parse_tile)]
    survey_at: Vec<choke::Tile>,
    /// Internal: play one scenario once and write its measurement here.
    #[arg(long, hide = true)]
    child: Option<PathBuf>,
    /// Count the instructions of this many ticks from the start of each window, in one more play
    /// of each scenario under Callgrind at one worker (`valgrind` must be installed); 0: none.
    #[arg(long, default_value_t = 0)]
    count_slice: u64,
    /// Count every slice twice, in two separate plays, to show that a count repeats.
    #[arg(long)]
    count_twice: bool,
    /// Internal: write the world at each counted window's first tick beside the child's report.
    #[arg(long, hide = true)]
    snapshot_out: bool,
    /// Internal: start from the snapshot in this file (`--snapshot-out`) instead of the scenario's start.
    #[arg(long, hide = true)]
    snapshot_in: Option<PathBuf>,
    /// A probe row (#1370 B0): `all-watched` watches the whole map (row 2),
    /// `still` keeps the units no person watches in place (row 3),
    /// `no-economy` stops the economy of unwatched land too (row 4). Never a real game.
    #[arg(long, value_enum, default_value_t = Unwatched::AsPlayed)]
    unwatched: Unwatched,
}

impl Options {
    /// The package directory: the flag, else the shared home's.
    fn package_directory(&self) -> PathBuf {
        self.package_directory
            .clone()
            .unwrap_or_else(pr::home::default_packages)
    }

    fn plan(&self, scenario: &Scenario, map_hash: &str, workers: usize) -> Plan {
        Plan {
            package_directory: self.package_directory(),
            map_hash: map_hash.to_owned(),
            scenario: scenario.id.to_owned(),
            seats: scenario.seats(self.seats),
            ticks: self.ticks.unwrap_or(scenario.ticks),
            seed: self.seed,
            late_percent: self.late_percent,
            workers,
            hash_every: self.hash_every.unwrap_or(scenario.hash_every),
            sample_every: self.sample_every.unwrap_or(scenario.sample_every),
            record_orders: !self.no_orders,
            count_slice: 0,
            snapshot_out: false,
            snapshot_in: None,
            stage_directory: self.stage_directory.clone(),
            unwatched: self.unwatched,
        }
    }

    /// The scenarios to play on the map `map_hash`: the one named, or the pull request set.
    fn scenarios(&self, map_hash: &str) -> Result<Vec<&'static Scenario>, BoxError> {
        match &self.scenario {
            Some(id) => {
                let scenario = scenarios::find(id)?;
                scenario.applies_to(map_hash)?;
                Ok(vec![scenario])
            }
            None => {
                let set = scenarios::pull_request_set(map_hash);
                let in_set = |scenario: &Scenario| set.iter().any(|kept| kept.id == scenario.id);
                let staged_elsewhere =
                    |s: &Scenario| !in_set(s) && !matches!(s.start, scenarios::Start::Stage(_));
                for left_out in scenarios::ALL
                    .iter()
                    .copied()
                    .filter(|s| staged_elsewhere(s))
                {
                    eprintln!(
                        "game score: {} is left out, it is staged on another map",
                        left_out.id
                    );
                }
                Ok(set)
            }
        }
    }
}

fn parse_tile(text: &str) -> Result<choke::Tile, String> {
    let (x, y) = text.split_once(',').ok_or("a tile is x,y")?;
    Ok((
        x.trim().parse().map_err(|_| "a tile is x,y")?,
        y.trim().parse().map_err(|_| "a tile is x,y")?,
    ))
}

fn no_package(directory: &Path) -> BoxError {
    format!(
        "no map package in {}: run `make game-map`, or pass --package-directory",
        directory.display()
    )
    .into()
}

/// The hash of the one package in `directory`, unless one is given.
fn resolve_hash(directory: &Path, given: Option<&str>) -> Result<String, BoxError> {
    if let Some(hash) = given {
        return Ok(hash.to_owned());
    }
    let mut hashes = Vec::new();
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(no_package(directory));
        }
        Err(error) => {
            return Err(format!("package directory {}: {error}", directory.display()).into());
        }
    };
    for entry in entries {
        let path = entry?.path();
        let stem = path.file_stem().and_then(|stem| stem.to_str());
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
            && let Some(stem) = stem
            && stem.len() == 64
            && stem.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            hashes.push(stem.to_owned());
        }
    }
    hashes.sort();
    match hashes.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(no_package(directory)),
        many => Err(format!(
            "{} map packages in {}: pass --map-hash, one of {many:?}",
            many.len(),
            directory.display()
        )
        .into()),
    }
}

/// The worker counts to play: 0 stands for this machine's cores.
fn worker_counts(requested: &[usize], cores: usize) -> Result<Vec<usize>, BoxError> {
    if requested.is_empty() {
        return Err("game-score: --workers names no worker count".into());
    }
    Ok(requested
        .iter()
        .map(|&count| if count == 0 { cores.max(1) } else { count })
        .collect())
}

/// The worker counts one scenario is played at: a scenario that is not the
/// same game at every count is played twice at its own.
fn counts_for(scenario: &Scenario, requested: &[usize]) -> Vec<usize> {
    match scenario.fixed_workers {
        Some(count) => vec![count, count],
        None => requested.to_vec(),
    }
}

fn revision() -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .unwrap_or_default()
}

/// One child process to run: one scenario at one worker count.
struct Job {
    scenario: usize,
    plan: Plan,
    out: PathBuf,
}

/// The children of every scenario, in the order of the report.
fn jobs(
    options: &Options,
    plans: &[(&'static Scenario, Vec<usize>)],
    hash: &str,
    directory: &Path,
) -> Vec<Job> {
    let mut jobs = Vec::new();
    for (scenario_index, (scenario, counts)) in plans.iter().enumerate() {
        let plan = options.plan(scenario, hash, counts.first().copied().unwrap_or(1));
        for (index, &workers) in counts.iter().enumerate() {
            jobs.push(Job {
                scenario: scenario_index,
                plan: Plan {
                    workers,
                    // Only the first one-worker run writes the snapshot the counted play starts from.
                    snapshot_out: options.count_slice > 0
                        && workers == 1
                        && index == 0
                        && matches!(scenario.start, scenarios::Start::Stage(_)),
                    ..plan.clone()
                },
                out: directory.join(format!(
                    "{}-run-{index}-workers-{workers}.json",
                    scenario.id
                )),
            });
        }
    }
    jobs
}

fn play_job(job: &Job) -> Result<Measurement, BoxError> {
    let plan = &job.plan;
    eprintln!(
        "game score: {}, {} seats, {} ticks, {} workers, map {}",
        plan.scenario,
        plan.seats,
        plan.ticks,
        plan.workers,
        &plan.map_hash[..8.min(plan.map_hash.len())]
    );
    let run = children::run(plan, &job.out)?;
    eprintln!(
        "game score: {} at {} workers took {:.1} s (start {:.1} s)",
        plan.scenario, plan.workers, run.native_seconds, run.setup_seconds
    );
    Ok(run)
}

/// Plays the jobs, one after the other or all at once, and groups the runs by scenario.
fn play_jobs(
    jobs: &[Job],
    scenarios: usize,
    parallel: bool,
) -> Result<Vec<Vec<Measurement>>, BoxError> {
    let runs: Vec<Result<Measurement, String>> = if parallel {
        std::thread::scope(|scope| {
            let handles: Vec<_> = jobs
                .iter()
                .map(|job| scope.spawn(move || play_job(job).map_err(|error| error.to_string())))
                .collect();
            handles
                .into_iter()
                .map(|handle| {
                    handle
                        .join()
                        .unwrap_or_else(|_| Err("a game score child panicked".to_owned()))
                })
                .collect()
        })
    } else {
        let mut runs = Vec::new();
        for job in jobs {
            runs.push(play_job(job).map_err(|error| error.to_string()));
            if runs.last().is_some_and(Result::is_err) {
                break;
            }
        }
        runs
    };
    let mut grouped: Vec<Vec<Measurement>> = (0..scenarios).map(|_| Vec::new()).collect();
    for (job, run) in jobs.iter().zip(runs) {
        grouped[job.scenario].push(run?);
    }
    Ok(grouped)
}

/// Compares the runs of one scenario, and replays them hashed at every tick when they differ.
fn conclude(
    options: &Options,
    scenario: &'static Scenario,
    hash: &str,
    counts: &[usize],
    runs: Vec<Measurement>,
    directory: &Path,
) -> Result<Played, BoxError> {
    let plan = options.plan(scenario, hash, counts.first().copied().unwrap_or(1));
    let mut verdict = judge::judge(&runs);
    if let Some(failed) = verdict
        .against
        .iter()
        .find(|comparison| !comparison.holds())
    {
        let prefix = format!("{}-", scenario.id);
        verdict.diagnosis = Some(children::diagnose(
            &plan.replay(failed),
            failed.workers,
            directory,
            &prefix,
        )?);
    }
    Ok(Played {
        scenario,
        plan,
        runs,
        verdict,
    })
}

pub fn run(mut options: Options) -> Result<(), BoxError> {
    options.package_directory = Some(options.package_directory());
    if let Some(out) = &options.child {
        let workers = *options
            .workers
            .first()
            .ok_or("game-score: no worker count")?;
        if workers == 0 {
            return Err("game-score: a child plays at a given worker count".into());
        }
        let id = options
            .scenario
            .as_deref()
            .ok_or("game-score: a child plays one named scenario")?;
        let hash = resolve_hash(&options.package_directory(), options.map_hash.as_deref())?;
        let plan = Plan {
            count_slice: options.count_slice,
            snapshot_out: options.snapshot_out,
            snapshot_in: options.snapshot_in.clone(),
            ..options.plan(scenarios::find(id)?, &hash, workers)
        };
        return play::run(&plan, out);
    }
    let hash = resolve_hash(&options.package_directory(), options.map_hash.as_deref())?;
    if options.survey_chokes {
        let out = options
            .out
            .parent()
            .unwrap_or(Path::new("."))
            .join("chokes.txt");
        fs::create_dir_all(out.parent().unwrap_or(Path::new(".")))?;
        return choke::survey_map(
            &options.package_directory(),
            &hash,
            &options.survey_at,
            &out,
        );
    }
    let selected = options.scenarios(&hash)?;
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let counts = worker_counts(&options.workers, cores)?;
    let directory = options
        .out
        .parent()
        .unwrap_or(Path::new("."))
        .join("children");
    fs::create_dir_all(&directory)?;
    let plans: Vec<(&'static Scenario, Vec<usize>)> = selected
        .into_iter()
        .map(|scenario| (scenario, counts_for(scenario, &counts)))
        .collect();
    let all = jobs(&options, &plans, &hash, &directory);
    let mut runs = play_jobs(&all, plans.len(), options.parallel)?.into_iter();
    let mut played = Vec::new();
    for (scenario, counts) in &plans {
        let runs = runs.next().unwrap_or_default();
        played.push(conclude(
            &options, scenario, &hash, counts, runs, &directory,
        )?);
    }
    // A failed count costs the instruction rows, never the numbers already played.
    if options.count_slice > 0
        && let Err(error) = counted::count(
            &mut played,
            options.count_slice,
            options.count_twice,
            &directory,
        )
    {
        eprintln!("game score: instructions not counted: {error}");
    }
    let title = format!(
        "game score: {} seats, seed {}, map {}",
        options.seats,
        options.seed,
        &hash[..8.min(hash.len())]
    );
    let table = report::table(&title, &played);
    let header = json!({
        "revision": revision(),
        "command": std::env::args().collect::<Vec<_>>(),
        "map_hash": hash,
        "package_directory": options.package_directory(),
        "orders_recorded": !options.no_orders,
        "cores": cores,
        // Wall times on a shared machine mean little without its load.
        "load": fs::read_to_string("/proc/loadavg").unwrap_or_default().trim(),
    });
    let report = report::json(header, &played, &table);
    fs::write(&options.out, serde_json::to_string_pretty(&report)? + "\n")?;
    eprintln!("{table}");
    eprintln!("game score: wrote {}", options.out.display());
    if played.iter().all(|scenario| scenario.verdict.holds) {
        Ok(())
    } else {
        Err("game score: runs at different worker counts played different games".into())
    }
}
