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
    let jobs = whole_workspace_jobs();
    let environment = [environment, &[("CARGO_BUILD_JOBS", jobs.as_str())]].concat();
    process::run_in(root, "cargo", &args, &environment, UNIT_BUDGET)
}

/// Compiler processes the memory limit of this container allows, at most the inherited
/// `CARGO_BUILD_JOBS`. Every value was set by a kernel OOM kill at 4 GiB: three heavy
/// compilers exceeded it on exhaustive and nightly builds (#734), so 2 GiB for each; the
/// aoe-harness test binary and its non-test twin peaked at 4.29 GB side by side and one job at
/// 3.5 GB (#1405, #1488), so 4 GiB for each job of a build holding aoe-harness. cargo shares
/// the same number of threads between the compilers, so one job also generates code on one
/// thread: a hosted runner's larger container (`gates/container-hosted.args`) gets more.
fn build_jobs(inherited: Option<&str>, limit_gib: Option<u64>, harness: bool) -> usize {
    const DEFAULT_GIB: u64 = 4;
    let each = if harness { 4 } else { 2 };
    let fits = (limit_gib.unwrap_or(DEFAULT_GIB) / each).max(1) as usize;
    let inherited = inherited.and_then(|jobs| jobs.parse::<usize>().ok());
    inherited.unwrap_or(2).clamp(1, fits)
}

/// The memory limit of this container; `None` without a finite one (a process on the host).
fn container_gib() -> Option<u64> {
    let bytes = std::fs::read_to_string("/sys/fs/cgroup/memory.max").ok()?;
    Some(bytes.trim().parse::<u64>().ok()? >> 30)
}

fn jobs_here(harness: bool) -> String {
    let inherited = std::env::var("CARGO_BUILD_JOBS").ok();
    build_jobs(inherited.as_deref(), container_gib(), harness).to_string()
}

pub(crate) fn workspace_build_jobs() -> String {
    jobs_here(false)
}

/// aoe-simulation counts like aoe-harness: the crate and its test build side by side passed 4 GiB
/// (#2666, and the daily qualification job, #2674); one job peaked at 2.8 GiB.
fn selection_build_jobs<P: AsRef<str>>(packages: &[P]) -> String {
    let heavy = ["aoe-harness", "aoe-simulation"];
    jobs_here(
        packages
            .iter()
            .any(|package| heavy.contains(&package.as_ref())),
    )
}

/// The whole-workspace unit run (a protected path such as the Makefile selects every crate)
/// always holds aoe-harness. So does clippy over the workspace: with four compilers
/// aoe-simulation and its tests were checked side by side, and a run of #2998 passed 4 GiB.
pub(crate) fn whole_workspace_jobs() -> String {
    jobs_here(true)
}

/// Budget of the source-qualification tier, which `test_unit` excludes. The
/// tier also holds the full-scale benchmark and timing measurements: the
/// navigation static measurement alone was observed at 20 m 44 s, so 1800 s no
/// longer covers the list. 3600 s leaves headroom over the roughly 40 minutes
/// of serial work the members add up to, and the CI job's timeout matches.
const SOURCE_BUDGET: Duration = Duration::from_secs(3600);

fn selected_args<'a>(packages: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut args = vec!["nextest", "run"];
    for package in packages {
        args.extend(["-p", package]);
    }
    args.extend(
        ARGS.iter()
            .filter(|arg| !matches!(**arg, "nextest" | "run" | "--workspace")),
    );
    args
}

/// A tier owns specific tests and must fail if none match.
pub(crate) fn tier_args<'a>(packages: &[&'a str], filter: &'a str) -> Vec<&'a str> {
    let mut args = selected_args(packages.iter().copied());
    args.extend(["--no-tests", "fail", "-E", filter]);
    args
}

/// Run exactly the tests of [`tiers::SOURCE_QUALIFICATION`]; fail when none match.
pub(crate) fn test_source_qualification() -> Result<(), ProcessError> {
    let include = tiers::include();
    let args = tier_args(tiers::SOURCE_QUALIFICATION_PACKAGES, include.as_str());
    let jobs = selection_build_jobs(tiers::SOURCE_QUALIFICATION_PACKAGES);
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

/// Cargo skips targets with unmet required-features even with --all-targets.
/// Check the instruction benchmarks both here and in the CI snapshot.
pub(crate) const CLIPPY: &[&str] = &[
    "clippy",
    "--workspace",
    "--all-targets",
    "--features",
    "aoe-simulation/callgrind,aoe-server/bench-fixtures",
    "--locked",
    "--",
    "-D",
    "warnings",
];

pub(crate) fn lint() -> Result<(), ProcessError> {
    let jobs = whole_workspace_jobs();
    process::run_with_env("cargo", CLIPPY, &[("CARGO_BUILD_JOBS", &jobs)], BUDGET)?;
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

// A broad PR splits the affected packages across runners. Keep smoke on one
// runner and give every new crate a home without maintaining a workspace list.
fn group(package: &str) -> &'static str {
    match package {
        "aoe-harness" => "harness",
        "aoe-simulation" => "simulation",
        "aoe-sdk" | "aoe-server" | "aoe-ai" => "sdk",
        _ => "rest",
    }
}

/// Run the affected tests (or all on an unknown change). The return value
/// identifies the one runner that also owns the preflight smoke workload.
pub(crate) fn test_unit(
    select: Option<String>,
    part: Option<String>,
) -> Result<bool, Box<dyn std::error::Error>> {
    let root = Path::new(".");
    let selection = select.and_then(|base| match affected::plan(root, &base) {
        Ok(selection) => Some(selection),
        Err(error) => {
            eprintln!("test-unit: selection failed ({error}); running the whole workspace");
            None
        }
    });
    if let Some(selection) = &selection {
        println!("{}", selection.line());
    }
    let mut names = selection.as_ref().and_then(affected::Selection::packages);
    let mut smoke = true;
    if let Some(part) = part {
        if !matches!(part.as_str(), "harness" | "simulation" | "sdk" | "rest") {
            return Err(format!("unknown CI unit group {part}").into());
        }
        let mut selected = match names {
            Some(names) => names,
            None => affected::metadata(root)?
                .into_iter()
                .map(|p| p.name)
                .collect(),
        };
        selected.retain(|name| group(name) == part);
        println!("test-unit group {part}: {}", selected.join(", "));
        names = Some(selected);
        smoke = part == "rest";
    }
    if !names.as_ref().is_some_and(Vec::is_empty) {
        run_scope(names.as_deref())?;
    }
    if let Some(selection) = selection {
        println!("{}", selection.line());
    }
    Ok(smoke)
}

fn run_scope(packages: Option<&[String]>) -> Result<(), ProcessError> {
    let root = Path::new(".");
    let mut doc = vec!["test"];
    if let Some(names) = packages {
        let exclude = tiers::exclude();
        let mut nextest = selected_args(names.iter().map(String::as_str));
        nextest.extend(["-E", exclude.as_str()]);
        // A selection can hold the heaviest test binaries (aoe-harness,
        // aoe-simulation, aoe-server), so it takes the workspace cap and budget
        // (#1143: four jobs were OOM-killed at the 4 GiB container cap).
        let jobs = selection_build_jobs(names);
        let environment = [("CARGO_BUILD_JOBS", jobs.as_str())];
        process::run_with_env("cargo", &nextest, &environment, UNIT_BUDGET)?;
        match affected::doctest_packages(root, names) {
            Ok(None) => {
                println!("test-unit: no selected crate has a library target; no doctests run");
                return Ok(());
            }
            Ok(Some(packages)) => doc.extend(packages.iter().flat_map(|p| ["-p", p.as_str()])),
            Err(error) => {
                eprintln!(
                    "test-unit: doctest selection failed ({error}); doctests of the whole workspace"
                );
                doc.push("--workspace");
            }
        }
    } else {
        run_in(root, &[])?;
        doc.push("--workspace");
    }
    doc.extend(["--doc", "--locked"]);
    process::run("cargo", &doc, BUDGET)
}

#[cfg(test)]
mod tests;
