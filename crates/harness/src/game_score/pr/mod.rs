//! Each CI job compares one saved stage with the merge base. Cache entries
//! are keyed by game inputs and the stage list. Only deterministic runs
//! enter the cache. The bumps workflow reports the measured batch to each merged PR.
mod base;
mod cache;
pub(crate) mod ci;
mod compare;
pub(crate) mod home;
pub(crate) use home::stale_schema;
mod key;
use key::{git, merge_base};
mod launch;
pub(crate) mod numbers;
mod real;
mod render;
mod rows;
pub(crate) mod spread;
mod verdict;

use super::BoxError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

// Include every workspace crate so a new server dependency cannot reuse a stale result.
fn game_inputs() -> Vec<String> {
    ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "crates"]
        .map(str::to_owned)
        .into()
}

fn ignored(path: &str) -> bool {
    path.ends_with(".md")
        || path.contains("/tests/")
        || path.contains("/benches/")
        || path.contains("/examples/")
        || path.starts_with("crates/client/")
        || path.starts_with("crates/rendering/")
        || (path.starts_with("crates/harness/")
            && path != "crates/harness/Cargo.toml"
            && !path.starts_with("crates/harness/src/game_score/"))
}
const SCHEMA: u32 = 1;

/// The result file. `ran` false means nothing was measured and `summary` says why.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(crate) struct Outcome {
    pub schema: u32,
    pub ran: bool,
    /// The commit the numbers are those of.
    pub head: String,
    pub base: Option<String>,
    /// One line: why nothing ran, or what the numbers say (at most 140 characters).
    pub summary: String,
    /// The job summary and every merged PR in the batch share this complete table.
    pub section: String,
    pub daily: Option<serde_json::Value>,
    /// A crash or worker disagreement fails the job.
    pub fault: Option<String>,
    pub regressions: Vec<Regression>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub(crate) struct Regression {
    pub scenario: String,
    pub window: String,
    pub number: String,
    pub percent: f64,
}

/// Counts from the measured window, independent of how the job summary
/// formats values and whether there was a base to compare with.
pub(crate) fn daily_counts(report: &Value, start: &str) -> Option<Value> {
    let measure = report
        .pointer("/scenarios/0/windows")?
        .as_array()?
        .iter()
        .find(|w| w["id"] == "measure")?;
    let counted = measure.pointer("/cost/counted")?;
    let phases = counted.get("phases")?.as_object()?;
    let mut parts = vec![("all parts", counted["per_tick"].as_u64()?)];
    for row in numbers::known() {
        if let Some(key) = row.path.strip_prefix("cost.counted.phases.")
            && let Some(n) = phases.get(key).and_then(Value::as_u64)
        {
            let name = row
                .label
                .strip_prefix("instructions per tick: ")
                .unwrap_or(key);
            parts.push((name.split('(').next()?.trim(), n));
        }
    }
    Some(serde_json::json!({
        "map": report.pointer("/header/map_hash")?,
        "start": start,
        "units": measure.pointer("/service/size/units")?,
        "over": counted["over_ticks"],
        "parts": parts,
    }))
}

impl Outcome {
    /// The verdict already filters out changes within the measured spread.
    pub(crate) fn drops(&self) -> String {
        self.regressions
            .iter()
            .map(|r| {
                let window = &r.window;
                format!("{}/{} {} {:+.1}%", r.scenario, window, r.number, r.percent)
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Everything the run needs, decided from the repository before any process starts.
pub(super) struct Run {
    pub root: PathBuf,
    pub home: PathBuf,
    pub head: String,
    /// The commit the branch is compared with; `None` when there is nothing to compare with (the
    /// reference run of a push to `dev`).
    pub base: Option<String>,
    pub map_hash: String,
    pub package_directory: PathBuf,
    pub branch_key: String,
    pub base_key: Option<String>,
    /// The working tree differs from HEAD in the game's inputs: the result is not the commit's,
    /// so it is not stored.
    pub dirty: bool,
    /// A link to the CI run that plays this, for the section's first line.
    pub run_link: Option<String>,
    /// Lines worth saying beside the numbers, before the run adds its own.
    pub notes: Vec<String>,
    pub stage: ci::staged::Staged,
}

pub(super) enum Plan {
    /// Nothing to measure: the reason, in one line.
    Skip(String),
    Run(Box<Run>),
}

/// What the branch's run handed back.
pub(super) struct BranchPlayed {
    /// `None` when the run crashed before it wrote its report.
    pub report: Option<Value>,
    pub crash: Option<String>,
}

/// The two ways to produce a report, injected so the flow is tested without a build.
pub(super) trait Runner {
    fn play_branch(&self, run: &Run) -> Result<BranchPlayed, BoxError>;
    /// Looks once more for `dev`'s numbers of the commit `_base` before it is built: `dev` may have
    /// left them while the branch played. `true` when the entry of `_key` is now in the results cache.
    fn look_again(&self, _: &Run, _base: &str, _key: &str) -> bool {
        false
    }
    /// Plays the same stage on the merge base at one worker.
    fn play_base(&self, run: &Run) -> Result<Value, BoxError>;
    /// Plays the stage of `run` at `seeds`, on the branch and on the merge base.
    fn play_seeds(&self, _: &Run, _: &[u64]) -> Result<ci::seeds::Played, BoxError> {
        Err("this runner plays one seed".into())
    }
}

fn plan(
    root: &Path,
    base: Option<&str>,
    packages: Option<&Path>,
    stage: ci::staged::Staged,
) -> Result<Plan, BoxError> {
    let inputs = game_inputs();
    let home = home::directory(root)?;
    // Absolute: the merge base's games run in the scratch worktree, another current directory.
    let package_directory = root.join(packages.map_or_else(home::default_packages, Path::to_owned));
    let map_hash = &stage.map_hash;
    if let Some(stale) = stale_schema(&package_directory.join(format!("{map_hash}.json"))) {
        return Ok(Plan::Skip(format!("map unavailable: {stale}")));
    }
    let head = git(root, &["rev-parse", "HEAD"])?;
    let base = base.map(|base| merge_base(root, base)).transpose()?;
    let played = stage.keyed_map();
    let keyed = |rev: &str| -> Result<String, BoxError> {
        Ok(key::Inputs::read(root, rev, &played, &inputs, &ignored)?.key())
    };
    Ok(Plan::Run(Box::new(Run {
        root: root.to_owned(),
        home,
        branch_key: keyed("HEAD")?,
        base_key: base.as_deref().map(keyed).transpose()?,
        dirty: key::dirty(root, &inputs, &ignored)?,
        head,
        base,
        map_hash: map_hash.clone(),
        package_directory,
        run_link: None,
        notes: Vec::new(),
        stage,
    })))
}

/// The key of the game code at `rev` on the map `map_hash`: what the numbers of a game are a
/// function of (`key.rs`). The nightly benchmark game skips a night when it is unchanged.
pub(crate) fn game_key(root: &Path, rev: &str, map_hash: &str) -> Result<String, BoxError> {
    let inputs = game_inputs();
    Ok(key::Inputs::read(root, rev, map_hash, &inputs, &ignored)?.key())
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn timing(side: &str, report: &Value, key: &str, notes: &mut Vec<String>) {
    if let (Some(build), Some(play)) = (
        report["build_seconds"].as_f64(),
        report["play_seconds"].as_f64(),
    ) {
        notes.push(format!(
            "{side}: built in {build:.1} s, played in {play:.1} s, entry {}",
            short(key)
        ));
    }
}

fn cached(
    side: &str,
    entry: cache::Entry,
    notes: &mut Vec<String>,
    started: std::time::Instant,
) -> Value {
    let age = unix_now().saturating_sub(entry.stored_at);
    let elapsed = started.elapsed().as_secs_f64();
    let played = entry.report["play_seconds"]
        .as_f64()
        .map(|s| format!(", originally played in {s:.1} s"))
        .unwrap_or_default();
    notes.push(format!(
        "{side}: cache hit (entry {}, made from {}), {age} s old, found in {elapsed:.2} s{played}",
        short(&entry.key),
        short(&entry.revision)
    ));
    entry.report
}

fn store(run: &Run, key: &str, revision: &str, report: &Value) {
    let entry = cache::Entry {
        key: key.to_owned(),
        revision: revision.to_owned(),
        stored_at: unix_now(),
        report: report.clone(),
    };
    if let Err(error) = cache::store(&home::results(&run.home), &entry) {
        eprintln!("game score: the result was not stored ({error})");
    }
}

/// The branch's numbers: the entry of its game state, or a run.
fn branch_side(
    run: &Run,
    runner: &dyn Runner,
    notes: &mut Vec<String>,
) -> Result<BranchPlayed, BoxError> {
    let started = std::time::Instant::now();
    let results = home::results(&run.home);
    if !run.dirty
        && let Some(entry) = cache::load(&results, &run.branch_key)
    {
        return Ok(BranchPlayed {
            report: Some(cached("this branch", entry, notes, started)),
            crash: None,
        });
    }
    let played = runner.play_branch(run)?;
    let holds = played.report.as_ref().is_some_and(|report| {
        report["scenarios"]
            .as_array()
            .into_iter()
            .flatten()
            .all(|scenario| scenario["determinism"]["holds"] == true)
    });
    if run.dirty {
        notes.push(
            "the working tree differs from HEAD in the game's inputs: this result is not stored"
                .to_owned(),
        );
    } else if let Some(report) = played.report.as_ref().filter(|_| holds) {
        timing("this branch", report, &run.branch_key, notes);
        store(run, &run.branch_key, &run.head, report);
    }
    Ok(played)
}

fn short(sha: &str) -> &str {
    &sha[..12.min(sha.len())]
}

/// Why the run is a fault, in one sentence: a crash, or two runs of one game that differ. A number
/// that moved is never one.
fn fault(verdicts: &verdict::Verdicts, crash: Option<&str>) -> Option<String> {
    if let Some(crash) = crash {
        return Some(format!("a real-map game crashed on this branch: {crash}"));
    }
    (!verdicts.determinism_holds)
        .then(|| "two runs of the same game played different games".to_owned())
}

/// Runs the plan: the branch, the merge base, then the comparison, the verdicts and the text.
fn execute(run: &Run, runner: &dyn Runner, spread: &spread::Spread) -> Result<Outcome, BoxError> {
    let mut notes = run.notes.clone();
    let BranchPlayed {
        report: branch,
        crash,
    } = branch_side(run, runner, &mut notes)?;
    let base = match (&branch, &run.base, &run.base_key) {
        (Some(_), Some(base), Some(key)) => base::side(run, runner, base, key, &mut notes),
        (Some(_), ..) => {
            notes.push("merge base: not available (nothing to compare with: this run is the reference for pull requests)".to_owned());
            None
        }
        (None, ..) => None,
    };
    notes.push(rows::counted_note(base.as_ref(), branch.as_ref()));
    let judge =
        |base: Option<&Value>, played: Option<&Value>, seeds: &str, spread: &spread::Spread| {
            let diffs = played.map_or_else(Vec::new, |played| compare::compare(base, played));
            let verdicts = verdict::verdicts(&verdict::Facts {
                branch: played,
                crash: crash.as_deref(),
                diffs: &diffs,
                spread,
                seeds,
            });
            (diffs, verdicts)
        };
    let (mut diffs, mut verdicts) = judge(base.as_ref(), branch.as_ref(), "one seed", spread);
    if let (Some(first_base), Some(first)) = (&base, &branch)
        && ci::seeds::wanted(&verdicts)
    {
        match ci::seeds::replay(run, runner, (first_base, first), spread) {
            Ok((base, branch, spread)) => {
                notes.push(ci::seeds::note(&verdicts));
                (diffs, verdicts) = judge(Some(&base), Some(&branch), ci::seeds::PLAYED, &spread);
            }
            Err(error) => notes.push(format!("judged at one seed: no other was played ({error})")),
        }
    }
    let page = render::Page {
        head: &run.head,
        base: run.base.as_deref(),
        map_hash: &run.map_hash,
        position: Some(&run.stage.list_hash),
        run_link: run.run_link.as_deref(),
        branch: branch.as_ref(),
        diffs: &diffs,
        verdicts: &verdicts,
        notes: &notes,
    };
    Ok(Outcome {
        schema: SCHEMA,
        ran: true,
        head: run.head.clone(),
        base: run.base.clone(),
        summary: verdicts.summary.clone(),
        section: render::section(&page),
        fault: fault(&verdicts, crash.as_deref()),
        daily: branch
            .as_ref()
            .and_then(|report| daily_counts(report, &run.stage.list_hash)),
        regressions: verdicts.regressions,
    })
}

#[cfg(test)]
#[path = "tests/fixtures.rs"]
mod fixtures;
#[cfg(test)]
#[path = "tests/flow.rs"]
mod tests;
