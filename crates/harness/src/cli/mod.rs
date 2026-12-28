mod dispatch;

use crate::{
    agents, ai_games, assets, e2e, game_map, game_score, jobs, ledger, native, perf_scale, review,
    ship,
};
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "aoe-harness", about = "AoeWorld development harness")]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Assets {
        #[command(subcommand)]
        command: assets::AssetCommand,
    },
    Doctor,
    /// Prepare the bounded synthetic coast used by fishing captures.
    FishingScenario,
    DiskPrecheck,
    /// Classify every worktree; `--apply` removes merged clean ones and idle ones' target/.
    CleanStale {
        #[arg(long)]
        apply: bool,
    },
    /// Stop the harness containers that a host suspend left running.
    Recover,
    Dev {
        #[command(subcommand)]
        command: DevCommand,
    },
    StructureCheck,
    ArchitectureCheck,
    DocsCheck,
    /// Load documented local map packages and saves without running a match.
    CheckFixtures {
        /// Report a fixture that fails to load as a warning instead of failing.
        #[arg(long)]
        report: bool,
    },
    GatesDocs,
    /// Make sure the owner's pinned map package exists locally; print its hash and directory (`make game-map`).
    GameMap(game_map::Options),
    /// Make the map of every place of gates/benchmark/locations.json, check its start, write gates/benchmark/pool.json (`make benchmark-pool`).
    BenchmarkPool(game_score::pool::MakeOptions),
    /// Say whether gates/benchmark/pool.json still matches the map generator (`make benchmark-pool-check`); never fails for that.
    BenchmarkPoolCheck,
    /// Play the nightly benchmark game on the place of the day and keep its stages (`make benchmark-stages`).
    BenchmarkStages(game_score::stages::Options),
    /// Write a save of a real game as a stage list (`make benchmark-stage-from-save`).
    BenchmarkStageFromSave(game_score::stages::save::Options),
    /// Play each stored stage list at several seeds and write how far each judged number moves (`make benchmark-spread`).
    BenchmarkSpread(game_score::stages::spread::Options),
    /// The nightly benchmark game's plan: the place of the day, its map, the key of the game code.
    BenchmarkNightlyPlan,
    /// Fetch the map of a place from the private draft release `benchmark-pool`.
    BenchmarkNightlyFetch {
        #[arg(long)]
        place: String,
        #[arg(long)]
        package_hash: String,
        #[arg(long, default_value = ".cache/benchmark/map")]
        out: std::path::PathBuf,
    },
    /// The morning summary of the nightly benchmark game's stage lists.
    BenchmarkNightlySummary {
        #[arg(long, default_value = ".cache/benchmark/stages")]
        directory: std::path::PathBuf,
    },
    /// Fetch a frozen late game from the draft pool, or pin the restored source cache.
    BenchmarkReferenceData {
        /// The place of the frozen game (`gates/benchmark/reference.json`).
        #[arg(long, default_value = "england")]
        place: String,
        #[arg(long)]
        freeze: bool,
    },
    /// Replay a frozen late game and summarize its measured rows.
    BenchmarkReference(game_score::stages::reference::Options),
    /// Download the original art with the owner's key, NIGHT_ART_TOKEN (docs/scale/nightly-film.md).
    NightArt {
        #[arg(long, default_value = "local-assets/night")]
        out: PathBuf,
    },
    /// Make the saved moments of the nightly game ready to be watched, for its film.
    NightMoments {
        /// The stage directory of the nightly game, which holds `moments`.
        #[arg(long, default_value = ".cache/benchmark/stages")]
        directory: PathBuf,
        /// The folder with the game's map.
        #[arg(long, default_value = ".cache/benchmark/map")]
        packages: PathBuf,
    },
    /// Post this nightly run's reference result on the scale issue.
    BenchmarkReferencePost,
    ScopeCheck {
        #[arg(long)]
        revision: Option<String>,
    },
    CoverageCheck {
        file: Option<PathBuf>,
    },
    Impact {
        #[arg(long)]
        base: Option<String>,
        paths: Vec<String>,
    },
    CiSelect,
    /// Build `reports/ci/index.html` and `data.json`: the CI numbers over time, from the CI performance comments and the Actions API.
    CiReport,
    /// Create the issue types and fields the planning tree uses when missing; PLANNING_APPLY=1 creates (docs/planning.md).
    PlanningSetup,
    /// Start issue TAKE_ISSUE: assign it to the caller, set it In progress, print its branch (docs/planning.md#take).
    Take,
    /// Open a worktree on `exp/N-idea` for an IDEA of Experiment EXPERIMENT_ISSUE and set it In progress (docs/planning.md#experiments).
    Experiment,
    /// Report Experiment EXPERIMENT_ISSUE from REPORT with DECISION: tag, comment, and file the Task that lands an adopted result (docs/planning.md#experiments).
    Report,
    /// Write the plan of Story PLAN_STORY into its issue body from the template (docs/plans/README.md).
    Plan,
    /// Review the plan in the body of Story PLAN_STORY with three lenses and post the verdict on it (docs/plans/README.md).
    PlanReview,
    /// Restate the success measure on planned Stories whose Tasks are all done (docs/plans/README.md).
    PlanCheck,
    /// Write the revert of merged pull request REVERT_PR on a `revert/N` branch (docs/lanes.md#revert).
    Revert,
    /// Check every open Dependabot pull request into dev and arm the bot-bump lane's (docs/lanes.md#bot-bump).
    BumpSweep,
    /// The public site: `build` its pages from the `site-data` history, `backfill` that history (docs/site.md).
    Site {
        #[command(subcommand)]
        command: crate::site::Command,
    },
    /// What CI will run for this branch against a base, and why, job by job.
    CiExplain {
        #[arg(long, default_value = "origin/dev")]
        base: String,
    },
    CiCheck,
    CiDispatchStatus,
    Fmt,
    FmtCheck,
    Lint,
    Deny,
    TestUnit,
    /// The slow source-qualification tests that `test-unit` excludes.
    TestSourceQualification,
    /// The seed sweeps and full-axis geodata round-trips that `test-unit` excludes.
    TestExhaustive,
    /// Print the nextest filter the coverage run uses (the test-unit tiers).
    CoverageFilter,
    /// Lend one whole suite to agents and launched sessions for a while.
    Lease {
        target: String,
        #[arg(default_value_t = 60)]
        minutes: u64,
    },
    /// Report delivery stages over the last TIMELINE_DAYS (default seven).
    Timeline,
    /// Run a Make job, refusing immediately if another long job holds its lock.
    Job {
        gate: String,
        #[arg(last = true, required = true)]
        argv: Vec<String>,
    },
    TestWasm,
    TestWasmFocused,
    TestE2e,
    /// Repeat chosen specs on chosen projects and tally passes against failures per test.
    E2eRepeat,
    /// Regenerate duration-balanced E2E shard weights from Playwright JSON reports.
    E2eDurations(e2e::shard::DurationsArgs),
    /// Join the shards' evidence into `reports/e2e/pass.json`.
    E2eEvidence,
    /// Deterministic frame work counters on a current map package.
    ClientFrameBench(e2e::client_frame::Options),
    TestCreatorSource,
    TestGeographicMatrix,
    TestGeographicVisuals,
    FuzzSmoke,
    FuzzNightly,
    PerfSmoke,
    /// Three late-game profiles; optionally check replays and collect instructions in the same slot.
    PerfLateGame {
        #[arg(long)]
        check: bool,
        /// Measure with economy sleep off (the replay oracle's other side).
        #[arg(long)]
        no_work_sleep: bool,
    },
    /// Compare the optimized client bundle with its baseline: the performance job's report.
    PerfBundle,
    /// Summarize a match telemetry JSONL in ten-minute windows.
    MatchTelemetry {
        path: PathBuf,
    },
    PerfFull,
    PerfPressure,
    PerfStress,
    /// Headless 100-player, 100,000-unit tick and server fan-out measurement.
    PerfScale(perf_scale::Options),
    /// Hundreds of armies crossing on open ground: the movement span split for group movement.
    PerfGroups(perf_scale::groups::Options),
    /// Callgrind instructions and last-level misses per movement stage, from `make perf-groups-instructions`.
    PerfStageCounters(perf_scale::stages::Options),
    /// The real server at scale: one human, Python AIs, a browser frame rate.
    ScaleMatch(perf_scale::scale_match::Options),
    /// Replay recorded owner-save commands without AIs, measuring instructions and thread CPU time.
    SaveReplay(perf_scale::save_replay::Options),
    /// The save replay at the merge base and the head, one table posted on the issue (`make measure ISSUE=N`).
    Measure,
    #[cfg(any(test, feature = "save-upgrade"))]
    /// Convert a save from snapshot 77 to 78 offline.
    SaveUpgrade(crate::save_upgrade::Options),
    /// The roadmap from the GitHub issue tree: goals, their open stories and status counts (docs/planning.md#roadmap).
    Roadmap,
    /// Seeded gameplay quality metrics and revision-keyed history.
    QualityMetrics(crate::quality_metrics::Options),
    /// Closed-loop in-process late-game match with Rust bots: ticks/s, hashes per worker count, Callgrind stages.
    MatchBench(perf_scale::match_bench::Options),
    /// A real game on a real map played by the Rust AI in process, measured and checked for determinism.
    GameScore(game_score::Options),
    /// What simplified play of land nobody looks at costs: moments of real games, watched and unwatched (docs/scale/fidelity.md).
    Fidelity(game_score::fidelity::Options),
    /// Small headless games played by the Rust AI, one JSON line per game with its result record.
    AiGames(Box<ai_games::Options>),
    /// Play one seat over standard input and output: today's AI as a seat program (docs/ai-league.md).
    AiSeat {
        /// A maintained tournament entry of this build.
        #[arg(long, conflicts_with = "config")]
        entry: Option<String>,
        /// A config file of today's AI.
        config: Option<std::path::PathBuf>,
    },
    /// Track economy, contact and research in long natural Rust AI matches.
    BalanceMatch(game_score::balance::Options),
    /// The game score of a pull request against its merge base, from the results cache or a build of the merge base (`make game-score-pr`).
    GameScorePr(game_score::pr::Options),
    /// The `game-score` job of CI: this commit against its merge base on the map of the Actions cache, written into the performance comment (`make game-score-ci`).
    GameScoreCi(game_score::pr::ci::Options),
    /// The `game-score` job of CI after its stage jobs: joins their sections into the performance comment and fails on a stage's fault (`make game-score-join`).
    GameScoreJoin(game_score::pr::ci::join::Options),
    /// Measure how much each judged number of the game score moves across seeds on the same code (`make game-score-spread`).
    GameScoreSpread(game_score::pr::spread::Options),
    #[command(name = "perf-soak-10")]
    PerfSoak10,
    #[command(name = "perf-soak-30")]
    PerfSoak30,
    /// Keep one game server up while clients come and go, and record its memory (`make perf-soak-game`).
    PerfSoakGame(crate::perf_soak::game::Options),
    PerfBaselinePropose,
    /// Fail when the optimized gzip WASM is over its baseline cap (the perf-bundle rule).
    PerfWasmSizeCheck,
    /// Post or rewrite the pull request's one informational CI performance comment.
    PerfComment,
    PerfHardwareCheck {
        #[arg(long, default_value = "reports/perf/hardware-environment.json")]
        environment: PathBuf,
        #[arg(long, default_value = "reports/perf/hardware-samples.json")]
        samples: PathBuf,
        #[arg(long, default_value = "baselines/perf/hardware.json")]
        baseline: PathBuf,
    },
    PreCommit,
    /// The static checks, the unit tests, or (default) both; CI runs the two parts in parallel.
    Preflight {
        #[arg(long, value_enum, default_value = "all")]
        part: native::part::PreflightPart,
    },
    HooksInstall,
    HooksCheck,
    #[command(flatten)]
    Agents(agents::Commands),
    #[command(flatten)]
    Ship(ship::Commands),
    #[command(flatten)]
    Review(review::Commands),
    #[command(flatten)]
    Ledger(ledger::Commands),
    ReleaseBuild,
    ReleasePublish,
    ReleaseSourceCheck,
    ReleaseMainSourceCheck,
    ReleaseVerifyPublished,
    ReleaseRehearsePublished,
    ReleaseSmokePublished,
    ReleaseVerify {
        manifest: Option<PathBuf>,
    },
    ReleaseRehearse {
        candidate: Option<PathBuf>,
        previous: Option<PathBuf>,
    },
    RepoPolicyCheck,
    /// Build or test the Python bindings of the AI SDK (`make sdk-python`, `make sdk-python-test`).
    SdkPython {
        #[command(subcommand)]
        action: crate::sdk_python::Action,
    },
    SourceCountryProbe(e2e::CountryProbeArgs),
    SourceQualify {
        #[arg(long)]
        package_directory: PathBuf,
        #[arg(long)]
        content_hash: String,
        #[arg(long)]
        geographic_package_directory: Option<PathBuf>,
        #[arg(long)]
        geographic_content_hash: Option<String>,
        #[arg(long)]
        scale_512_package_directory: Option<PathBuf>,
        #[arg(long)]
        scale_512_content_hash: Option<String>,
        #[arg(long)]
        scale_16384_package_directory: Option<PathBuf>,
        #[arg(long)]
        scale_16384_content_hash: Option<String>,
        #[arg(long)]
        scale_262144_package_directory: Option<PathBuf>,
        #[arg(long)]
        scale_262144_content_hash: Option<String>,
        #[arg(long)]
        scale_only: bool,
        #[arg(long, default_value_t = 1_200_000)]
        max_ticks: u64,
    },
}
#[derive(Subcommand)]
enum DevCommand {
    Start,
    Down,
    Status,
    Logs,
}

pub(crate) fn main() {
    // The subcommand's name is the gate it runs: a heavy gate is the make target of that name.
    let matches = Args::command().get_matches();
    let gate = matches.subcommand_name().unwrap_or_default().to_owned();
    let args = Args::from_arg_matches(&matches).unwrap_or_else(|error| error.exit());
    // The one read of the long-job variables: every gate, hook and ship run below takes this.
    let slots = jobs::JobEnv::process();
    if let Err(error) = dispatch::run(args.command, &gate, &slots) {
        eprintln!("error: {error}");
        std::process::exit(jobs::lock::exit_code(error.as_ref()));
    }
}
