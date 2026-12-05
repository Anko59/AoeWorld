//! `make benchmark-spread` (#1109 step 11b): how far each stage row moves by chance on the lists
//! of the night. Each stage is played at several seeds on the same code, one worker each, with
//! batches sized by the memory a seed needs. A stage's seed is the order its units are laid in,
//! so each seed is another game from the same state. The spread of every judged number goes to
//! `<stage directory>/spread.json` with the hash of each list it was measured on. A stage job of a
//! pull request judges its stage with it when the list is the same (`pr::spread::with_stage`).
use crate::game_score::pr::ci::staged::Staged;
use crate::game_score::pr::spread::{self, Measured};
use clap::Args;
use serde_json::Value;
use std::{
    fs,
    io::BufReader,
    path::{Path, PathBuf},
    process::Command,
    thread,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The file beside the lists.
pub(crate) const FILE: &str = "spread.json";

#[derive(Args, Debug)]
pub(crate) struct Options {
    /// The directory of the lists; the spread is written there.
    #[arg(long, default_value = ".cache/benchmark/stages")]
    stage_directory: PathBuf,
    /// The directory that holds the lists' map package.
    #[arg(long, default_value = ".cache/benchmark/map")]
    package_directory: PathBuf,
    /// The stages to measure.
    #[arg(long, value_delimiter = ',', default_value = "early,middle,late")]
    stages: Vec<String>,
    /// Seeds 1 to this.
    #[arg(long, default_value_t = 6)]
    seeds: u64,
}

fn today() -> String {
    Command::new("date")
        .args(["-u", "+%Y-%m-%d"])
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .unwrap_or_default()
}

/// Leave room for the spread process and memory outside a game's RSS, plus variation by seed.
const BATCH_RESERVE_MIB: u64 = 256;
const SEED_RESERVE_MIB: u64 = 64;

struct SeedMemory {
    cap_mib: Option<u64>,
    peak_mib: u64,
}

impl SeedMemory {
    fn new(cap_mib: Option<u64>) -> Self {
        Self {
            cap_mib,
            peak_mib: 0,
        }
    }

    fn observe(&mut self, report: &Value) {
        let peak = report["scenarios"][0]["determinism"]["runs"][0]["peak_memory_mib"]
            .as_u64()
            .filter(|&peak| peak > 0);
        match peak {
            Some(peak) => self.peak_mib = self.peak_mib.max(peak),
            None => self.cap_mib = None,
        }
    }

    fn batch_size(&self, cores: usize) -> usize {
        let Some(cap) = self.cap_mib.filter(|_| self.peak_mib > 0) else {
            return 1;
        };
        let budget = cap.saturating_sub(BATCH_RESERVE_MIB);
        let per_seed = self.peak_mib.saturating_add(SEED_RESERVE_MIB);
        (budget / per_seed).min(cores as u64).max(1) as usize
    }
}

/// The Linux Docker cgroup has a finite byte limit. Without one, play one game at a time.
fn container_memory_mib() -> Option<u64> {
    let bytes = fs::read_to_string("/sys/fs/cgroup/memory.max").ok()?;
    Some(bytes.trim().parse::<u64>().ok()? / (1024 * 1024))
}

fn play_seed(
    options: &Options,
    staged: &Staged,
    exe: &Path,
    work: &Path,
    seed: u64,
) -> Result<Value> {
    // A directory per seed: `game-score` writes its children beside its report.
    let directory = work.join(format!("{}-seed-{seed}", staged.scenario));
    fs::create_dir_all(&directory)?;
    let out = directory.join("report.json");
    // Spread only reads service rows from these independent runs.
    let status = Command::new(exe)
        .args(["game-score", "--scenario", &staged.scenario, "--map-hash"])
        .arg(&staged.map_hash)
        .arg("--package-directory")
        .arg(&options.package_directory)
        .arg("--stage-directory")
        .arg(&options.stage_directory)
        .args(["--seed", &seed.to_string(), "--workers", "1", "--no-orders"])
        .args(["--hash-every", &u64::MAX.to_string(), "--out"])
        .arg(&out)
        .status()?;
    if !status.success() {
        return Err(format!("{} at seed {seed} failed: {status}", staged.scenario).into());
    }
    Ok(serde_json::from_reader(BufReader::new(fs::File::open(
        out,
    )?))?)
}

/// Play the first seed alone, then use the largest observed peak to admit later batches.
fn play(options: &Options, staged: &Staged, work: &Path) -> Result<Vec<Value>> {
    let exe = std::env::current_exe()?;
    let cores = thread::available_parallelism().map_or(1, usize::from);
    let mut memory = SeedMemory::new(container_memory_mib());
    if let Some(cap) = memory.cap_mib {
        eprintln!("benchmark-spread: {} memory cap {cap} MiB", staged.scenario);
    }
    let mut remaining = 1..=options.seeds;
    let mut reports = Vec::new();
    loop {
        let seeds: Vec<_> = remaining.by_ref().take(memory.batch_size(cores)).collect();
        let Some(first) = seeds.first() else { break };
        eprintln!(
            "benchmark-spread: {} from seed {first}, {} at once",
            staged.scenario,
            seeds.len()
        );
        // Joining the scope also reaps siblings if a seed fails.
        let batch = thread::scope(|scope| {
            let children: Vec<_> = seeds
                .into_iter()
                .map(|seed| {
                    let exe = &exe;
                    scope.spawn(move || {
                        play_seed(options, staged, exe, work, seed)
                            .map_err(|error| error.to_string())
                    })
                })
                .collect();
            children
                .into_iter()
                .map(|child| {
                    child
                        .join()
                        .map_err(|_| "benchmark-spread: a seed thread panicked".to_owned())?
                })
                .collect::<std::result::Result<Vec<_>, _>>()
        })?;
        for report in batch {
            memory.observe(&report);
            reports.push(report);
        }
    }
    Ok(reports)
}

pub(crate) fn run(options: Options) -> Result<()> {
    let work = options.stage_directory.join("spread-runs");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work)?;
    let mut merged: Option<spread::Spread> = None;
    for stage in &options.stages {
        let staged = Staged::read(&options.stage_directory, stage)?;
        let reports = play(&options, &staged, &work)?;
        let measured = Measured {
            commit: super::super::revision(),
            date: today(),
            seeds: (1..=options.seeds).collect(),
            workers: 1,
            measure: "mad_percent is the median absolute deviation over the median across the seeds, \
                      in percent; min and max are the extremes across the seeds, in the number's own \
                      unit; a stage's seed is the order its units are laid in"
                .to_owned(),
            lists: [(staged.scenario.clone(), staged.list_hash.clone())].into(),
        };
        let one = spread::measure(&reports, measured)?;
        eprint!("{}", spread::table(&one));
        match &mut merged {
            None => merged = Some(one),
            Some(all) => {
                all.measured.lists.extend(one.measured.lists);
                all.scenarios.extend(one.scenarios);
            }
        }
    }
    let _ = fs::remove_dir_all(&work);
    let merged = merged.ok_or("benchmark-spread: no stage to measure")?;
    let path = options.stage_directory.join(FILE);
    fs::write(&path, serde_json::to_string_pretty(&merged)? + "\n")?;
    eprintln!(
        "benchmark-spread: {} stages at {} seeds, wrote {}",
        merged.measured.lists.len(),
        options.seeds,
        path.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests;
