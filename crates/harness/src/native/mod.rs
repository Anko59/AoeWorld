//! Fixed native test policy with final failure output, not authenticated evidence.
use crate::process::{self, ProcessError};
use std::{path::Path, time::Duration};

pub(crate) mod affected;
pub(crate) mod part;
pub(crate) mod tiers;

const ARGS: &[&str] = &[
    "nextest",
    "run",
    "--workspace",
    "--locked",
    "--no-fail-fast",
    "--failure-output",
    "final",
    "--success-output",
    "never",
];
const BUDGET: Duration = Duration::from_secs(600);
/// Wall-clock allowance of the unit leg's cargo call (build and run of the whole workspace):
/// a guard against a hang, never a judge of runner speed. A passing `static (unit)` job took
/// 15.9 min at the median and 21.6 min at most over 120 `ci.yml` runs (2026-11-30), and five
/// runs were killed by the former 1200 s allowance while still finishing tests, three of them
/// at their last test. 2400 s is 1.8 times the slowest passing job and, with the doctest budget and
/// 10 min of setup, ends before the job's 60 min timeout. A single hung test is ended by the per-test limit of
/// `.config/nextest.toml` (1200 s, above twice the slowest passing test, 516 s), and a
/// deadline names the tests still running.
const UNIT_BUDGET: Duration = Duration::from_secs(2400);

/// Preserve the existing test set and deadline. Explicit reporter arguments
/// override inherited Nextest reporter settings, without increasing capture size.
/// Git environment clearing belongs to process::run_in; other credentials and
/// PATH are not isolated by this helper.
pub(crate) fn run_in(root: &Path, environment: &[(&str, &str)]) -> Result<(), ProcessError> {
    let exclude = tiers::exclude();
    let args = [ARGS, &["-E", exclude.as_str()]].concat();
    let jobs = whole_workspace_unit_jobs();
    let environment = [environment, &[("CARGO_BUILD_JOBS", jobs.as_str())]].concat();
    process::run_in(root, "cargo", &args, &environment, UNIT_BUDGET)
}

/// Most compiler processes a whole-workspace test build may run at once.
///
/// Measured cold at `--workspace`: the aoe-harness test binary needs about
/// 2.0 GiB of rustc memory and its non-test twin 1.4 GiB, aoe-simulation and
/// aoe-server tests 1.2 GiB each. Any three of those together exceed the shared
/// 4 GiB container cap (kernel OOM kill on `exhaustive` and the nightly), while
/// any two fit. Every test build here takes it: a unit-test selection can
/// hold the same heavy binaries.
const WORKSPACE_BUILD_JOBS: usize = 2;

/// The inherited `CARGO_BUILD_JOBS`, capped at [`WORKSPACE_BUILD_JOBS`].
pub(crate) fn workspace_build_jobs() -> String {
    capped_jobs(std::env::var("CARGO_BUILD_JOBS").ok().as_deref()).to_string()
}

/// Compiler processes for a selected unit run. The aoe-harness test binary
/// and its non-test twin no longer fit the 4 GiB container cap side by side
/// (#1405: two jobs peaked at 4.29 GB and were OOM-killed with only
/// aoe-harness selected; one job peaked at 3.5 GB), so a selection holding it
/// builds one crate at a time.
fn selection_build_jobs(packages: &[String]) -> String {
    if packages.iter().any(|package| package == "aoe-harness") {
        "1".to_owned()
    } else {
        workspace_build_jobs()
    }
}

/// The whole-workspace unit run (a protected path such as the Makefile selects
/// every crate) always holds aoe-harness, so it builds one crate at a time too:
/// with two jobs it was OOM-killed at the cap in CI and locally (#1488).
fn whole_workspace_unit_jobs() -> String {
    selection_build_jobs(&["aoe-harness".to_owned()])
}

fn capped_jobs(inherited: Option<&str>) -> usize {
    let inherited = inherited.and_then(|jobs| jobs.parse::<usize>().ok());
    inherited.map_or(WORKSPACE_BUILD_JOBS, |jobs| {
        jobs.clamp(1, WORKSPACE_BUILD_JOBS)
    })
}

/// Budget of the source-qualification tier, which `test_unit` excludes. The
/// tier also holds the full-scale benchmark and timing measurements: the
/// navigation static measurement alone was observed at 20 m 44 s, so 1800 s no
/// longer covers the list. 3600 s leaves headroom over the roughly 40 minutes
/// of serial work the members add up to, and the CI job's timeout matches.
const SOURCE_BUDGET: Duration = Duration::from_secs(3600);

/// A tier's nextest arguments: build and run only the packages that own its
/// tests (the workspace run would also compile every other test binary, the
/// harness's among them), with the reporter settings of [`ARGS`], and fail
/// when the filter matches no test.
pub(crate) fn tier_args<'a>(packages: &[&'a str], filter: &'a str) -> Vec<&'a str> {
    let mut args = vec!["nextest", "run"];
    for package in packages {
        args.extend(["-p", package]);
    }
    args.extend(
        ARGS.iter()
            .filter(|arg| !matches!(**arg, "nextest" | "run" | "--workspace")),
    );
    args.extend(["--no-tests", "fail", "-E", filter]);
    args
}

/// Run exactly the tests of [`tiers::SOURCE_QUALIFICATION`]; fail when none match.
pub(crate) fn test_source_qualification() -> Result<(), ProcessError> {
    let include = tiers::include();
    let args = tier_args(tiers::SOURCE_QUALIFICATION_PACKAGES, include.as_str());
    let jobs = workspace_build_jobs();
    let environment = [("CARGO_BUILD_JOBS", jobs.as_str())];
    process::run_with_env("cargo", &args, &environment, SOURCE_BUDGET)
}

/// Budget of the exhaustive tier, which `test_unit` excludes.
const EXHAUSTIVE_BUDGET: Duration = Duration::from_secs(1800);

/// Run exactly the tests of [`tiers::EXHAUSTIVE`]; fail when none match.
pub(crate) fn test_exhaustive() -> Result<(), ProcessError> {
    let include = tiers::include_exhaustive();
    let args = tier_args(tiers::EXHAUSTIVE_PACKAGES, include.as_str());
    let jobs = workspace_build_jobs();
    let environment = [("CARGO_BUILD_JOBS", jobs.as_str())];
    process::run_with_env("cargo", &args, &environment, EXHAUSTIVE_BUDGET)
}

pub(crate) fn deny() -> Result<(), ProcessError> {
    process::run("cargo", &["deny", "--locked", "check"], BUDGET)
}

pub(crate) fn lint() -> Result<(), ProcessError> {
    let args = ["clippy", "--workspace", "--all-targets", "--locked"];
    process::run(
        "cargo",
        &[args.as_slice(), &["--", "-D", "warnings"]].concat(),
        BUDGET,
    )?;
    process::run("cargo", &wasm_check_args(), BUDGET)
}

/// Compile the test targets of every package the wasm runner executes, for
/// wasm32, so wasm-only test code that stops compiling fails the static checks.
/// It checks compilation only: clippy is not denied for wasm32 yet.
pub(crate) fn wasm_check_args() -> Vec<&'static str> {
    let mut args = vec![
        "check",
        "--locked",
        "--target",
        "wasm32-unknown-unknown",
        "--tests",
    ];
    for package in crate::wasm_test::packages() {
        args.extend(["-p", package]);
    }
    args
}

/// The unit tests of the workspace, or, when `select` names a merge base and
/// this run may select, of the crates affected by the changes since it. The
/// selection line is printed first and last, so the gate evidence keeps it.
pub(crate) fn test_unit(select: Option<String>) -> Result<(), ProcessError> {
    let selection = select.and_then(|base| match affected::plan(Path::new("."), &base) {
        Ok(selection) => Some(selection),
        Err(error) => {
            eprintln!("test-unit: selection failed ({error}); running the whole workspace");
            None
        }
    });
    test_unit_selection(selection)
}

/// [`test_unit`] for a selection already made: CI's select job decides it once for the
/// pull request, and the unit leg runs what the manifest says.
pub(crate) fn test_unit_selection(
    selection: Option<affected::Selection>,
) -> Result<(), ProcessError> {
    let Some(selection) = selection else {
        return run_scope(None);
    };
    println!("{}", selection.line());
    let result = match selection.packages() {
        Some(packages) if packages.is_empty() => Ok(()),
        packages => run_scope(packages.as_deref()),
    };
    println!("{}", selection.line());
    result
}

fn run_scope(packages: Option<&[String]>) -> Result<(), ProcessError> {
    let scope: Vec<&str> = match packages {
        None => vec!["--workspace"],
        Some(packages) => packages.iter().flat_map(|p| ["-p", p.as_str()]).collect(),
    };
    if packages.is_none() {
        run_in(Path::new("."), &[])?;
    } else {
        let exclude = tiers::exclude();
        let nextest: Vec<&str> = ARGS
            .iter()
            .flat_map(|arg| match *arg {
                "--workspace" => scope.clone(),
                other => vec![other],
            })
            .chain(["-E", exclude.as_str()])
            .collect();
        // A selection can hold the heaviest test binaries (aoe-harness,
        // aoe-simulation, aoe-server), so it takes the workspace cap and budget
        // (#1143: four jobs were OOM-killed at the 4 GiB container cap).
        let jobs = selection_build_jobs(packages.unwrap_or_default());
        let environment = [("CARGO_BUILD_JOBS", jobs.as_str())];
        process::run_with_env("cargo", &nextest, &environment, UNIT_BUDGET)?;
    }
    let doc_scope: Vec<String> = match packages {
        None => vec!["--workspace".to_owned()],
        Some(names) => match affected::library_crates(Path::new("."), names) {
            Ok(libs) if libs.is_empty() => {
                println!("test-unit: no selected crate has a library target; no doctests run");
                return Ok(());
            }
            Ok(libs) => libs
                .into_iter()
                .flat_map(|p| ["-p".to_owned(), p])
                .collect(),
            Err(error) => {
                eprintln!(
                    "test-unit: doctest selection failed ({error}); doctests of the whole workspace"
                );
                vec!["--workspace".to_owned()]
            }
        },
    };
    let mut doc = vec!["test"];
    doc.extend(doc_scope.iter().map(String::as_str));
    doc.extend(["--doc", "--locked"]);
    process::run("cargo", &doc, BUDGET)
}

#[cfg(test)]
mod tests;
