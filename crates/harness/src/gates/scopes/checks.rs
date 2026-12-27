use super::*;
use std::time::{Duration, Instant};

fn timed<T>(kind: &str, name: &str, operation: impl FnOnce() -> Result<T>) -> Result<T> {
    let start = Instant::now();
    let result = operation();
    eprintln!(
        "pre-commit {kind} {name}: {:.3}s",
        start.elapsed().as_secs_f64()
    );
    result
}

/// One step of the static checks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Step {
    Fmt,
    Structure,
    Architecture,
    Docs,
    Clippy,
    WasmCheck,
}

/// The steps a run executes. The first four compile nothing; clippy and the wasm check, which
/// compile the workspace, run only when `compile` (CI's `checks` leg, `make preflight`). The
/// commit hook never compiles: CI does, and an agent runs `make lint` when it wants to know first.
pub(super) fn steps(compile: bool) -> Vec<Step> {
    let mut steps = vec![Step::Fmt, Step::Structure, Step::Architecture, Step::Docs];
    if compile {
        steps.extend([Step::Clippy, Step::WasmCheck]);
    }
    steps
}

pub(super) fn clippy_args() -> Vec<&'static str> {
    vec![
        "clippy",
        "--workspace",
        "--all-targets",
        "--locked",
        "--",
        "-D",
        "warnings",
    ]
}

/// Consecutive static operations share the validation at their boundary.
pub(super) struct Sequence<'a>(&'a Snapshot);

impl<'a> Sequence<'a> {
    pub(super) fn start(snapshot: &'a Snapshot) -> Result<Self> {
        timed("validation", "start", || snapshot.verify_inputs())?;
        Ok(Self(snapshot))
    }

    pub(super) fn check(
        &self,
        name: &str,
        operation: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<()> {
        let result = timed("phase", name, || operation(self.0.root()));
        // Check even a failed operation before returning its result.
        timed("validation", name, || self.0.verify_inputs())?;
        result
    }
}

/// Runs `steps(compile)` on the snapshot of `kind`.
pub(super) fn run(source: &Path, kind: Kind, compile: bool) -> Result<()> {
    let source = fs::canonicalize(source)?;
    let snapshot = timed("phase", "index/export", || Snapshot::prepare(&source, kind))?;
    let clippy = clippy_args();
    let home = crate::process::cargo_cache::home(&source)?;
    let home = home.to_str().ok_or("non-UTF-8 Cargo cache path")?;
    let target = source.join("target");
    let target = target.to_str().ok_or("non-UTF-8 Cargo target path")?;
    // Cache/outputs are outside the exported input; ignored evidence is not copied.
    let sequence = Sequence::start(&snapshot)?;
    let cargo_with = |name: &str, args: &[&str], budget: u64, more: &[(&str, &str)]| {
        let mut environment = vec![("CARGO_TARGET_DIR", target), ("CARGO_HOME", home)];
        environment.extend(more);
        sequence.check(name, |root| {
            let budget = Duration::from_secs(budget);
            crate::process::run_in(root, "cargo", args, &environment, budget)?;
            Ok(())
        })
    };
    let cargo = |name: &str, args: &[&str], budget: u64| cargo_with(name, args, budget, &[]);
    let jobs = crate::native::whole_workspace_jobs();
    for step in steps(compile) {
        match step {
            Step::Fmt => {
                for args in crate::format_invocations(true) {
                    cargo("fmt", &args, 120)?;
                }
            }
            Step::Structure => sequence.check("structure", |root| {
                crate::policy::structure(root).map_err(|error| error.into())
            })?,
            Step::Architecture => sequence.check("architecture", |root| {
                crate::architecture::check_with_source(root, &source)
            })?,
            Step::Docs => sequence.check("docs", crate::gates::docs_gate)?,
            Step::Clippy => {
                cargo_with(
                    "clippy native",
                    &clippy,
                    600,
                    &[("CARGO_BUILD_JOBS", &jobs)],
                )?;
            }
            Step::WasmCheck => cargo("wasm check", &crate::native::wasm_check_args(), 600)?,
        }
    }
    if !compile {
        println!(
            "static checks: nothing compiled here; clippy, the wasm check and the tests run in CI (make lint to run clippy by hand)"
        );
    }
    println!(
        "static input: {}",
        serde_json::to_string(&snapshot.identity)?
    );
    Ok(())
}
