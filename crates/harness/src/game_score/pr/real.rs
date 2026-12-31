//! Play the same list with the branch and merge base release binaries.
use super::{BoxError, BranchPlayed, Run, Runner, base, ci, ci::seeds::Played, home, launch};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(super) struct Real {
    /// The GitHub repository whose `dev` leaves references (`ci::reference`); `None`: not looked for.
    repository: Option<String>,
    base: std::cell::OnceCell<Result<base::Checkout, String>>,
}

impl Real {
    pub(super) fn new(repository: Option<String>) -> Self {
        Self {
            repository,
            base: std::cell::OnceCell::new(),
        }
    }

    /// The initial play and the other seeds use the same source and target.
    fn checkout(&self, run: &Run) -> Result<&Path, BoxError> {
        let revision = run.base.as_deref().ok_or("there is no merge base")?;
        match self.base.get_or_init(|| {
            base::Checkout::new(&run.root, &run.home, revision).map_err(|error| error.to_string())
        }) {
            Ok(checkout) => {
                run.stage.lend(&run.root, checkout.path())?;
                Ok(checkout.path())
            }
            Err(error) => Err(error.clone().into()),
        }
    }

    fn base_target(&self, run: &Run, checkout: &Path) -> PathBuf {
        let target = launch::target(checkout);
        if let Err(error) = launch::lend_libraries(&launch::target(&run.root), &target) {
            eprintln!("game score: the merge base compiles its libraries again ({error})");
        }
        target
    }
}

/// Ticks counted by Callgrind in every window (`game_score::counted`): about a
/// minute of Valgrind per counted window on a late game, the rest of the play at its slow pace.
pub(super) const COUNT_SLICE: u64 = 20;

/// Whether `run`'s builds carry line tables, which phases need (`profile`): a stage asked for.
fn line_tables(run: &Run) -> bool {
    run.stage.asked
}

/// The flags every game score child takes to find the map.
fn map_flags(run: &Run) -> Vec<String> {
    vec![
        "--package-directory".into(),
        run.package_directory.display().to_string(),
        "--map-hash".into(),
        run.map_hash.clone(),
        "--stage-directory".into(),
        run.stage.directory.display().to_string(),
        "--scenario".into(),
        run.stage.scenario.clone(),
    ]
}

/// The branch checks determinism at 1 and 4 workers. The base supplies the comparison at 1.
fn flags(run: &Run, out: &Path, workers: &str) -> Vec<String> {
    let mut flags = map_flags(run);
    flags.extend(["--count-slice".to_owned(), COUNT_SLICE.to_string()]);
    if std::env::var("GITHUB_EVENT_NAME").as_deref() == Ok("push") {
        flags.push("--count-twice".into());
    }
    flags.extend(["--workers".to_owned(), workers.to_owned()]);
    flags.extend(["--out".to_owned(), out.display().to_string()]);
    flags
}

fn read(path: &Path, build: f64, play: f64) -> Option<Value> {
    let mut report: Value = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    report["build_seconds"] = build.into();
    report["play_seconds"] = play.into();
    Some(report)
}

/// A directory the run writes its reports and order logs into, emptied first so an old file is
/// never read as this run's.
fn scratch(run: &Run, name: &str) -> Result<PathBuf, BoxError> {
    let directory = run.root.join(".cache/game-score/pr").join(name);
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory)?;
    Ok(directory)
}

/// Use Cargo's own target for each revision. On a reference hit the
/// binary may still need building for the additional seeds.
fn play_side(
    run: &Run,
    side: &str,
    (root, target): (&Path, &Path),
    seeds: &[u64],
) -> Result<Vec<Value>, BoxError> {
    let built = launch::build(root, target, line_tables(run))?;
    if !built.success {
        return Err(format!("the release build of the {side}: {}", built.tail_text()).into());
    }
    let binary = launch::binary(target);
    let play = |seed: &u64| -> Result<Value, BoxError> {
        let out = scratch(run, &format!("{side}-seed-{seed}"))?.join("game-score.json");
        let flags = seed_flags(run, *seed, &out);
        let command = launch::game_score(&binary, root, target, &flags);
        let played = launch::run(command, launch::deadline(&flags))?;
        read(&out, built.seconds, played.seconds).ok_or_else(|| {
            format!(
                "the {side} at seed {seed} did not finish: {}",
                played.fault_text()
            )
            .into()
        })
    };
    seeds.iter().map(play).collect()
}

/// The flags of a game that is only compared by its numbers, at `seed`.
pub(super) fn seed_flags(run: &Run, seed: u64, out: &Path) -> Vec<String> {
    let mut flags = map_flags(run);
    flags.extend(["--seed".to_owned(), seed.to_string()]);
    flags.extend(["--workers", "1", "--no-orders", "--hash-every"].map(str::to_owned));
    flags.extend([u64::MAX.to_string(), "--out".to_owned()]);
    flags.push(out.display().to_string());
    flags
}

impl Runner for Real {
    /// Release-builds this checkout, then plays every scenario at every worker count in turn.
    fn play_branch(&self, run: &Run) -> Result<BranchPlayed, BoxError> {
        let directory = scratch(run, "branch")?;
        let target = launch::target(&run.root);
        let built = launch::build(&run.root, &target, line_tables(run))?;
        if !built.success {
            return Ok(BranchPlayed {
                report: None,
                crash: Some(format!(
                    "the release build of this branch failed: {}",
                    built.tail_text()
                )),
            });
        }
        let out = directory.join("game-score.json");
        let binary = launch::binary(&target);
        let flags = flags(run, &out, "1,4");
        let deadline = launch::deadline(&flags);
        let command = launch::game_score(&binary, &run.root, &target, &flags);
        let played = launch::run(command, deadline)?;
        let report = read(&out, built.seconds, played.seconds);
        // A run that differs between worker counts still writes its report and says so in it.
        let crash = report.is_none().then(|| {
            format!(
                "the real-map games of this branch did not finish: {}",
                played.fault_text()
            )
        });
        Ok(BranchPlayed { report, crash })
    }

    fn look_again(&self, run: &Run, base: &str, key: &str) -> bool {
        let results = home::results(&run.home);
        self.repository
            .as_deref()
            .is_some_and(|repository| ci::find(&run.root, repository, (key, Some(base)), &results))
    }

    /// Use a separate checkout and target so the two binaries cannot get mixed up.
    fn play_base(&self, run: &Run) -> Result<Value, BoxError> {
        let checkout = self.checkout(run)?;
        let target = self.base_target(run, checkout);
        let built = launch::build(checkout, &target, line_tables(run))?;
        if !built.success {
            return Err(format!("its release build failed: {}", built.tail_text()).into());
        }
        let directory = scratch(run, "base")?;
        let binary = launch::binary(&target);
        let out = directory.join("game-score.json");
        let flags = flags(run, &out, "1");
        let command = launch::game_score(&binary, checkout, &target, &flags);
        let finished = launch::run(command, launch::deadline(&flags))?;
        let report = read(&out, built.seconds, finished.seconds)
            .ok_or_else(|| format!("playing it failed: {}", finished.tail_text()))?;
        Ok(report)
    }

    /// Each side with its own program: kept from its first play, or built from its own files.
    fn play_seeds(&self, run: &Run, seeds: &[u64]) -> Result<Played, BoxError> {
        let own = launch::target(&run.root);
        let branch = play_side(run, "branch", (&run.root, &own), seeds)?;
        let checkout = self.checkout(run)?;
        let target = self.base_target(run, checkout);
        let base = play_side(run, "base", (checkout, &target), seeds)?;
        Ok(Played { branch, base })
    }
}
