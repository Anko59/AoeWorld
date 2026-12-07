//! The runner that builds and plays for real: the branch with its own release binary, the merge
//! base with the release binary of the scratch worktree (`base`). Run by hand on an agent's
//! machine (`LOCAL`) and by the `game-score` job of CI (`CI`).
use super::{BasePlayed, BoxError, BranchPlayed, Run, Runner, base, launch};
use serde_json::{Value, json};
use std::{fs, path::Path, thread, time::Instant};

pub(super) struct Real {
    /// The worker counts the branch is played at, `1,4` for instance.
    pub workers: &'static str,
    /// The merge base is built into the checkout's own `target/` (CI: the dependencies are there
    /// and the runner is gone after the job) and not into one of its own that outlives the run
    /// (the scratch worktree of an agent's machine keeps its build for the next merge base).
    pub shared_target: bool,
}

impl Real {
    /// The agent's machine: 1 against 4 workers, not against every core. Several agents ship at once
    /// on one machine, and the determinism check needs two different counts, not the widest one.
    pub const LOCAL: Self = Self {
        workers: "1,4",
        shared_target: false,
    };
    /// A runner of four cores that plays one run at a time.
    pub const CI: Self = Self {
        workers: "1,4",
        shared_target: true,
    };
}

/// Ticks counted by Callgrind from the start of every window (`game_score::counted`): about a
/// minute of Valgrind per counted window on a late game, the rest of the play at its slow pace.
pub(super) const COUNT_SLICE: u64 = 20;

/// The counting flags where Valgrind is installed (the image of the CI job) and `binary` knows
/// them: a merge base from before counting has no such flag. A push to `dev` counts twice: the
/// merge-base column of every pull request then shows that a count repeats.
fn count_flags(binary: &Path) -> Vec<String> {
    let valgrind = std::process::Command::new("valgrind")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success());
    let knows = std::process::Command::new(binary)
        .args(["game-score", "--help"])
        .output()
        .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains("--count-slice"));
    if !valgrind || !knows {
        return Vec::new();
    }
    let mut flags = vec!["--count-slice".to_owned(), COUNT_SLICE.to_string()];
    if std::env::var("GITHUB_EVENT_NAME").is_ok_and(|event| event == "push") {
        flags.push("--count-twice".to_owned());
    }
    flags
}

/// The stages whose instructions a `game-stage` job counts. Valgrind replays a stage's 1,220 ticks
/// at about seven times their pace: 6 minutes on the early stage, about 13 on the middle one and 33
/// on the late one (england, 2026-12-03), twice per job when the merge base is played too. Only the
/// early stage fits the job's 40 minutes beside the rest of CI; the others report native numbers.
pub(super) const COUNTED_STAGES: &[&str] = &["stage-early"];

/// Whether `run` counts instructions: every run but a stage outside `COUNTED_STAGES` that nobody
/// asked to count.
pub(super) fn counts(run: &Run) -> bool {
    run.stage
        .as_ref()
        .is_none_or(|stage| stage.asked || COUNTED_STAGES.contains(&stage.scenario.as_str()))
}

/// Whether `run`'s builds carry line tables, which phases need (`profile`): a stage asked for.
fn line_tables(run: &Run) -> bool {
    run.stage.as_ref().is_some_and(|stage| stage.asked)
}

/// The flags every game score child takes to find the map, and to count where `binary` can.
fn map_flags(run: &Run, binary: &Path) -> Vec<String> {
    let mut flags = vec![
        "--package-directory".to_owned(),
        run.package_directory.display().to_string(),
        "--map-hash".to_owned(),
        run.map_hash.clone(),
    ];
    if let Some(stage) = &run.stage {
        flags.extend([
            "--stage-directory".to_owned(),
            stage.directory.display().to_string(),
        ]);
    }
    if counts(run) {
        flags.extend(count_flags(binary));
    }
    flags
}

/// The flags of the branch's run: every scenario at every count, one child after the other. The
/// numbers of the game do not depend on the count: two different counts are the determinism check.
/// Not `--parallel`: the late stage's children each peak at about 1.8 GiB, and two of them with
/// the harness do not fit the job's 4 GiB cap (#1408).
pub(super) fn branch_flags(run: &Run, binary: &Path, out: &Path, workers: &str) -> Vec<String> {
    let mut flags = map_flags(run, binary);
    flags.extend(["--workers".to_owned(), workers.to_owned()]);
    if let Some(stage) = &run.stage {
        flags.extend(["--scenario".to_owned(), stage.scenario.clone()]);
    }
    flags.extend(["--out".to_owned(), out.display().to_string()]);
    flags
}

fn read(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// A directory the run writes its reports and order logs into, emptied first so an old file is
/// never read as this run's.
fn scratch(run: &Run, name: &str) -> Result<std::path::PathBuf, BoxError> {
    let directory = run.root.join(".cache/game-score/pr").join(name);
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory)?;
    Ok(directory)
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
                build_seconds: built.seconds,
                play_seconds: 0.0,
            });
        }
        let out = directory.join("game-score.json");
        let binary = launch::binary(&target);
        let flags = branch_flags(run, &binary, &out, self.workers);
        let deadline = launch::deadline(&flags);
        let command = launch::game_score(&binary, &run.root, &target, &flags);
        let played = launch::run(command, deadline)?;
        let report = read(&out);
        // A run that differs between worker counts still writes its report and says so in it.
        let crash = report.is_none().then(|| {
            format!(
                "the real-map games of this branch did not finish: {}",
                played.fault_text()
            )
        });
        Ok(BranchPlayed {
            report,
            crash,
            build_seconds: built.seconds,
            play_seconds: played.seconds,
        })
    }

    /// Moves the scratch worktree to the merge base, builds it, and plays each scenario of the
    /// branch in a process of its own, at one worker.
    fn play_base(&self, run: &Run, scenarios: &[String]) -> Result<BasePlayed, BoxError> {
        let base = run
            .base
            .as_deref()
            .ok_or("there is no merge base to play")?;
        let checkout = base::prepare(&run.root, &run.home, base)?;
        let target = launch::target(if self.shared_target {
            &run.root
        } else {
            &checkout
        });
        let built = launch::build(&checkout, &target, line_tables(run))?;
        if !built.success {
            return Err(format!("its release build failed: {}", built.tail_text()).into());
        }
        let directory = scratch(run, "base")?;
        let binary = launch::binary(&target);
        let started = Instant::now();
        let results: Vec<Result<Option<Value>, String>> = thread::scope(|scope| {
            let handles: Vec<_> = scenarios
                .iter()
                .map(|id| {
                    let out = directory.join(format!("{id}.json"));
                    let mut flags = map_flags(run, &binary);
                    flags.extend(["--scenario".to_owned(), id.clone()]);
                    flags.extend(["--workers".to_owned(), "1".to_owned(), "--out".to_owned()]);
                    flags.push(out.display().to_string());
                    let deadline = launch::deadline(&flags);
                    let command = launch::game_score(&binary, &checkout, &target, &flags);
                    scope.spawn(move || -> Result<Option<Value>, String> {
                        let finished =
                            launch::run(command, deadline).map_err(|error| error.to_string())?;
                        if let Some(report) = read(&out) {
                            return Ok(Some(report));
                        }
                        // A scenario the merge base does not have, or has staged on another map, is
                        // no reason to refuse the others.
                        if finished.tail.iter().any(|line| {
                            line.contains("no scenario")
                                || line.contains("is staged at a choke of map")
                        }) {
                            return Ok(None);
                        }
                        Err(finished.tail_text())
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| {
                    handle
                        .join()
                        .unwrap_or_else(|_| Err("a game score child panicked".to_owned()))
                })
                .collect()
        });
        let mut reports = Vec::new();
        for result in results {
            match result {
                Ok(Some(report)) => reports.push(report),
                Ok(None) => {}
                Err(tail) => return Err(format!("playing it failed: {tail}").into()),
            }
        }
        if reports.is_empty() {
            return Err("it has none of the scenarios of this branch".into());
        }
        Ok(BasePlayed {
            report: merge(reports),
            build_seconds: built.seconds,
            play_seconds: started.elapsed().as_secs_f64(),
        })
    }
}

/// The scenarios of the reports that played, in one report with the first one's header.
pub(super) fn merge(reports: Vec<Value>) -> Value {
    let header = reports
        .first()
        .map_or(Value::Null, |report| report["header"].clone());
    let scenarios: Vec<Value> = reports
        .iter()
        .flat_map(|report| report["scenarios"].as_array().cloned().unwrap_or_default())
        .collect();
    json!({ "schema": super::super::report::SCHEMA, "name": "game score", "header": header, "scenarios": scenarios })
}
