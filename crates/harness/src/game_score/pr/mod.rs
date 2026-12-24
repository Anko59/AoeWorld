//! The game score of a pull request, against its merge base: what the `game-score` job of CI runs
//! on every pull request that can affect the game (`ci`, `gates/ci-rules.json`), and what an agent
//! runs by hand with `make game-score-pr` to see the same table before it ships.
//!
//! The `service` numbers of a game are a function of the game's code, the map and the scenarios
//! (`key`), so the merge base is never played twice for the same game state: its report is kept
//! in the shared home (`home`, `cache`), and only a miss builds and plays it, in one persistent
//! scratch worktree (`base`). The branch is played every time its state is new, as the game
//! score plays it (`launch`, `real`). The two reports are compared number by number (`compare`),
//! judged, when the game differs, only for the numbers that moved beyond what they do across
//! seeds on the same code (`spread`, `declare`, `verdict`), and
//! written as the game section of the performance comment and as terminal text (`render`).
//! The PR join checks explanations of key regressions. See docs/scale/game-score.md.
mod base;
mod cache;
pub(crate) mod ci;
mod compare;
mod declare;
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
use clap::Args;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// The job of `gates/ci-rules.json` whose inputs the results cache hashes.
const JOB: &str = "game-score";
/// How long a merge base waits for the scratch worktree another ship is using: about the time that
/// ship needs for its own merge base.
const WAIT: Duration = if cfg!(test) {
    Duration::from_millis(400)
} else {
    Duration::from_secs(15 * 60)
};
const SCHEMA: u32 = 1;

#[derive(Args, Debug, Clone)]
pub struct Options {
    /// The branch the pull request goes into: its merge base with HEAD is what HEAD is compared with.
    #[arg(long, default_value = "origin/dev")]
    base: String,
    /// The pull request description: its `game-score:` lines declare the numbers that got worse
    /// on purpose.
    #[arg(long)]
    description: Option<PathBuf>,
    /// Where the result is written: the comment, the summary and the terminal text.
    #[arg(long, default_value = ".cache/game-score/pr.json")]
    out: PathBuf,
    /// The directory that holds the map package. Omitted: `packages` of the shared home.
    #[arg(long)]
    package_directory: Option<PathBuf>,
    /// The package to play on. Omitted: the only package of the directory.
    #[arg(long)]
    map_hash: Option<String>,
}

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
    /// The game section of the performance comment; empty when nothing ran.
    pub section: String,
    /// The same, for the terminal.
    pub terminal: String,
    /// Why the run is a fault: the game crashed, two runs of one game differed, or a number crossed
    /// a limit of `rows.json` (or a limit stands without seven days of still `dev` numbers). Never
    /// a number that moved without a limit.
    pub fault: Option<String>,
    /// The fault is a crash.
    pub crashed: bool,
    pub regressions: Vec<declare::Declaration>,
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
    pub description: String,
    /// A link to the CI run that plays this, for the section's first line.
    pub run_link: Option<String>,
    /// Lines worth saying beside the numbers, before the run adds its own.
    pub notes: Vec<String>,
    /// The stage of the nightly benchmark game played alone; `None`: the scenarios of the map.
    pub stage: Option<ci::staged::Staged>,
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
    pub build_seconds: f64,
    pub play_seconds: f64,
}

pub(super) struct BasePlayed {
    pub report: Value,
    pub build_seconds: f64,
    pub play_seconds: f64,
}

/// The two ways to produce a report, injected so the flow is tested without a build.
pub(super) trait Runner {
    fn play_branch(&self, run: &Run) -> Result<BranchPlayed, BoxError>;
    /// Builds and plays the merge base at one worker, the scenarios of `scenarios`.
    fn play_base(&self, run: &Run, scenarios: &[String]) -> Result<BasePlayed, BoxError>;
    /// Plays the stage of `run` at `seeds`, on the branch and on the merge base.
    fn play_seeds(&self, _: &Run, _: &[u64]) -> Result<ci::seeds::Played, BoxError> {
        Err("this runner plays one seed".into())
    }
}

/// What to run on: the branch is HEAD, `base` the ref whose merge base with HEAD it is compared
/// with (`None`: nothing to compare with).
pub(super) struct Request<'a> {
    pub base: Option<&'a str>,
    pub description: Option<&'a Path>,
    pub package_directory: Option<&'a Path>,
    pub map_hash: Option<&'a str>,
    /// A stage of the nightly benchmark game to play alone: its list names the map.
    pub stage: Option<&'a ci::staged::Staged>,
}

/// Decides from the repository what to play and the keys of both sides. Nothing is played when
/// the map is not there.
pub(super) fn plan(root: &Path, request: &Request<'_>) -> Result<Plan, BoxError> {
    let inputs = crate::gates::select::job_inputs_at(root, JOB)?;
    let home = home::directory(root)?;
    // Absolute: the merge base's games run in the scratch worktree, another current directory.
    let package_directory = root.join(
        request
            .package_directory
            .map_or_else(home::default_packages, Path::to_owned),
    );
    let wanted = request.stage.map(|stage| stage.map_hash.as_str());
    let map_hash = match super::resolve_hash(&package_directory, wanted.or(request.map_hash)) {
        Ok(hash) => hash,
        Err(error) => return Ok(Plan::Skip(format!("map unavailable: {error}"))),
    };
    if let Some(stale) = stale_schema(&package_directory.join(format!("{map_hash}.json"))) {
        return Ok(Plan::Skip(format!("map unavailable: {stale}")));
    }
    let head = git(root, &["rev-parse", "HEAD"])?;
    let base = request
        .base
        .map(|base| merge_base(root, base))
        .transpose()?;
    let ignored = |path: &str| inputs.ignores(path);
    let keyed = |rev: &str| -> Result<String, BoxError> {
        // A stage is another game than the map's scenarios: its scenario and list join the key.
        let played = request
            .stage
            .map_or_else(|| map_hash.clone(), |stage| stage.keyed_map());
        Ok(key::Inputs::read(root, rev, &played, &inputs.paths, &ignored)?.key())
    };
    let description = match request.description {
        Some(path) => fs::read_to_string(path)
            .map_err(|error| format!("description {}: {error}", path.display()))?,
        None => String::new(),
    };
    Ok(Plan::Run(Box::new(Run {
        root: root.to_owned(),
        home,
        branch_key: keyed("HEAD")?,
        base_key: base.as_deref().map(keyed).transpose()?,
        dirty: key::dirty(root, &inputs.paths, &ignored)?,
        head,
        base,
        map_hash,
        package_directory,
        description,
        run_link: None,
        notes: Vec::new(),
        stage: request.stage.cloned(),
    })))
}

/// The key of the game code at `rev` on the map `map_hash`: what the numbers of a game are a
/// function of (`key.rs`). The nightly benchmark game skips a night when it is unchanged.
pub(crate) fn game_key(root: &Path, rev: &str, map_hash: &str) -> Result<String, BoxError> {
    let inputs = crate::gates::select::job_inputs_at(root, JOB)?;
    let ignored = |path: &str| inputs.ignores(path);
    Ok(key::Inputs::read(root, rev, map_hash, &inputs.paths, &ignored)?.key())
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn worker_counts(report: &Value) -> Vec<usize> {
    report["scenarios"][0]["determinism"]["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|run| run["workers"].as_u64().map(|count| count as usize))
        .collect()
}

fn scenario_ids(report: &Value) -> Vec<String> {
    report["scenarios"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|scenario| scenario["id"].as_str().map(str::to_owned))
        .collect()
}

fn cached(entry: cache::Entry, lookup_seconds: f64) -> (Value, render::Source) {
    let source = render::Source::Cached {
        key: entry.key.clone(),
        age_seconds: unix_now().saturating_sub(entry.stored_at),
        revision: entry.revision.clone(),
        play_seconds: entry.build_seconds + entry.play_seconds,
        lookup_seconds,
    };
    (entry.report, source)
}

fn store(run: &Run, key: &str, revision: &str, report: &Value, seconds: (f64, f64)) {
    let entry = cache::Entry {
        key: key.to_owned(),
        revision: revision.to_owned(),
        stored_at: unix_now(),
        workers: worker_counts(report),
        build_seconds: seconds.0,
        play_seconds: seconds.1,
        report: cache::slim(report),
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
) -> Result<(Option<Value>, Option<String>, render::Source), BoxError> {
    let results = home::results(&run.home);
    let started = Instant::now();
    if !run.dirty
        && let Some(entry) = cache::load(&results, &run.branch_key)
    {
        let (report, source) = cached(entry, started.elapsed().as_secs_f64());
        return Ok((Some(report), None, source));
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
        store(
            run,
            &run.branch_key,
            &run.head,
            report,
            (played.build_seconds, played.play_seconds),
        );
    }
    let source = render::Source::Played {
        build_seconds: played.build_seconds,
        play_seconds: played.play_seconds,
        key: (!run.dirty && holds).then(|| run.branch_key.clone()),
    };
    Ok((played.report, played.crash, source))
}

fn short(sha: &str) -> &str {
    &sha[..12.min(sha.len())]
}

/// The merge base's numbers: the entry of its game state, or a build and a run. A base that
/// cannot be built is a line, not an error: the branch's numbers are still worth showing.
fn base_side(
    run: &Run,
    runner: &dyn Runner,
    (base, base_key): (&str, &str),
    scenarios: &[String],
) -> (Option<Value>, render::Source) {
    let results = home::results(&run.home);
    let started = Instant::now();
    if let Some(entry) = cache::load(&results, base_key) {
        let (report, source) = cached(entry, started.elapsed().as_secs_f64());
        return (Some(report), source);
    }
    let unplayable = |error: &dyn std::fmt::Display| {
        (
            None,
            render::Source::Unavailable(format!(
                "the merge base {} could not be played: {error}",
                short(base)
            )),
        )
    };
    // The scratch worktree is shared by every checkout: one merge base at a time. Whoever held it
    // may have stored the entry this run is after.
    let _held = match base::lock(&run.home, WAIT) {
        Ok(held) => held,
        Err(error) => return unplayable(&error),
    };
    if let Some(entry) = cache::load(&results, base_key) {
        let (report, source) = cached(entry, started.elapsed().as_secs_f64());
        return (Some(report), source);
    }
    match runner.play_base(run, scenarios) {
        Ok(played) => {
            store(
                run,
                base_key,
                base,
                &played.report,
                (played.build_seconds, played.play_seconds),
            );
            let source = render::Source::Played {
                build_seconds: played.build_seconds,
                play_seconds: played.play_seconds,
                key: Some(base_key.to_owned()),
            };
            (Some(played.report), source)
        }
        Err(error) => unplayable(&error),
    }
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
    let (branch, crash, branch_source) = branch_side(run, runner, &mut notes)?;
    let scenarios = branch.as_ref().map(scenario_ids).unwrap_or_default();
    let (base, base_source) = match (&branch, &run.base, &run.base_key) {
        (Some(_), Some(base), Some(key)) => {
            base_side(run, runner, (base.as_str(), key.as_str()), &scenarios)
        }
        (Some(_), ..) => (
            None,
            render::Source::Unavailable(
                "nothing to compare with: this run is the reference for pull requests".to_owned(),
            ),
        ),
        (None, ..) => (
            None,
            render::Source::Unavailable("the branch crashed".to_owned()),
        ),
    };
    notes.push(rows::counted_note(base.as_ref(), branch.as_ref()));
    let (declarations, unreadable) = declare::parse(&run.description);
    let judge = |base: Option<&Value>, played: Option<&Value>, seeds: &str| {
        let diffs = played.map_or_else(Vec::new, |played| compare::compare(base, played));
        let verdicts = verdict::verdicts(&verdict::Facts {
            branch: played,
            crash: crash.as_deref(),
            diffs: &diffs,
            declarations: &declarations,
            unreadable: &unreadable,
            spread,
            seeds,
        });
        (diffs, verdicts)
    };
    let (mut diffs, mut verdicts) = judge(base.as_ref(), branch.as_ref(), "one seed");
    if let (Some(first_base), Some(first)) = (&base, &branch)
        && ci::seeds::wanted(run, &verdicts)
    {
        match ci::seeds::replay(run, runner, (first_base, first)) {
            Ok((base, branch)) => {
                notes.push(ci::seeds::note(&verdicts));
                (diffs, verdicts) = judge(Some(&base), Some(&branch), ci::seeds::PLAYED);
            }
            Err(error) => notes.push(format!("judged at one seed: no other was played ({error})")),
        }
    }
    let page = render::Page {
        head: &run.head,
        base: run.base.as_deref(),
        map_hash: &run.map_hash,
        run_link: run.run_link.as_deref(),
        branch: branch.as_ref(),
        diffs: &diffs,
        verdicts: &verdicts,
        notes: &notes,
        branch_source: &branch_source,
        base_source: &base_source,
    };
    Ok(Outcome {
        schema: SCHEMA,
        ran: true,
        head: run.head.clone(),
        base: run.base.clone(),
        summary: verdicts.summary.clone(),
        section: render::section(&page),
        terminal: render::terminal(&page),
        fault: fault(&verdicts, crash.as_deref()),
        crashed: crash.is_some(),
        regressions: verdicts.regressions,
    })
}

fn skipped(root: &Path, reason: &str) -> Result<Outcome, BoxError> {
    Ok(Outcome {
        schema: SCHEMA,
        ran: false,
        head: git(root, &["rev-parse", "HEAD"])?,
        summary: reason.chars().take(140).collect(),
        ..Outcome::default()
    })
}

/// `make game-score-pr`: the branch against its merge base with `--base`, printed.
pub fn run(options: Options) -> Result<(), BoxError> {
    let root = PathBuf::from(git(Path::new("."), &["rev-parse", "--show-toplevel"])?);
    let request = Request {
        base: Some(&options.base),
        description: options.description.as_deref(),
        package_directory: options.package_directory.as_deref(),
        map_hash: options.map_hash.as_deref(),
        stage: None,
    };
    let outcome = match plan(&root, &request)? {
        Plan::Skip(reason) => skipped(&root, &reason)?,
        Plan::Run(run) => execute(&run, &real::Real::LOCAL, spread::Spread::committed()?)?,
    };
    if let Some(parent) = options.out.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&options.out, serde_json::to_string(&outcome)? + "\n")?;
    if outcome.ran {
        eprint!("{}", outcome.terminal);
    }
    eprintln!("game score: {}", outcome.summary);
    Ok(())
}

#[cfg(test)]
#[path = "tests/fixtures.rs"]
mod fixtures;
#[cfg(test)]
#[path = "tests/flow.rs"]
mod tests;
