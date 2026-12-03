//! `make benchmark-spread` (#1109 step 11b): how far each stage row moves by chance on the lists
//! of the night. Each stage is played at several seeds on the same code, one worker each, as many
//! at once as the machine has cores; a stage's seed is the order its units are laid in, so each
//! seed is another game from the same state. The spread of every judged number goes to
//! `<stage directory>/spread.json` with the hash of each list it was measured on. A stage job of a
//! pull request judges its stage with it when the list is the same (`pr::spread::with_stage`).
use crate::game_score::pr::ci::staged::Staged;
use crate::game_score::pr::spread::{self, Measured};
use clap::Args;
use serde_json::Value;
use std::{fs, path::PathBuf, process::Command};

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

/// Plays `staged` at every seed, `cores` at once, and reads the reports back.
fn play(options: &Options, staged: &Staged, work: &std::path::Path) -> Result<Vec<Value>> {
    let exe = std::env::current_exe()?;
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let seeds: Vec<u64> = (1..=options.seeds).collect();
    let mut reports = Vec::new();
    for batch in seeds.chunks(cores) {
        let mut children = Vec::new();
        for &seed in batch {
            // A directory per seed: `game-score` writes its children beside its report.
            let directory = work.join(format!("{}-seed-{seed}", staged.scenario));
            fs::create_dir_all(&directory)?;
            let out = directory.join("report.json");
            let child = Command::new(&exe)
                .args(["game-score", "--scenario", &staged.scenario, "--map-hash"])
                .arg(&staged.map_hash)
                .arg("--package-directory")
                .arg(&options.package_directory)
                .arg("--stage-directory")
                .arg(&options.stage_directory)
                .args(["--seed", &seed.to_string(), "--workers", "1", "--out"])
                .arg(&out)
                .spawn()?;
            children.push((seed, out, child));
        }
        for (seed, out, mut child) in children {
            let status = child.wait()?;
            if !status.success() {
                return Err(format!("{} at seed {seed} failed: {status}", staged.scenario).into());
            }
            reports.push(serde_json::from_str(&fs::read_to_string(&out)?)?);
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
