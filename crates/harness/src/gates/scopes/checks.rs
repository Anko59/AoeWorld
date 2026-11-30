use super::*;
use std::time::{Duration, Instant};

fn phase<T>(name: &str, operation: impl FnOnce() -> Result<T>) -> Result<T> {
    let start = Instant::now();
    let result = operation();
    eprintln!(
        "pre-commit phase {name}: {:.3}s",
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

/// Runs `steps(compile)` on the snapshot of `kind`.
pub(super) fn run(source: &Path, kind: Kind, compile: bool) -> Result<()> {
    let source = fs::canonicalize(source)?;
    let snapshot = phase("index/export", || Snapshot::prepare(&source, kind))?;
    let clippy = clippy_args();
    let home = crate::process::cargo_cache::home(&source)?;
    let home = home.to_str().ok_or("non-UTF-8 Cargo cache path")?;
    let target = source.join("target");
    let target = target.to_str().ok_or("non-UTF-8 Cargo target path")?;
    // Cache/outputs are outside the exported input; ignored evidence is not copied.
    let checked = |name: &str, operation: &dyn Fn(&Path) -> Result<()>| {
        let start = Instant::now();
        let mut elapsed = Duration::ZERO;
        let result = snapshot.run_checked(|root| {
            let inner = Instant::now();
            let result = operation(root);
            elapsed = inner.elapsed();
            eprintln!("pre-commit phase {name}: {:.3}s", elapsed.as_secs_f64());
            result
        });
        eprintln!(
            "pre-commit validation {name}: {:.3}s",
            start.elapsed().saturating_sub(elapsed).as_secs_f64()
        );
        result
    };
    let cargo = |name: &str, args: &[&str], budget: u64| -> Result<()> {
        checked(name, &|root| {
            crate::process::run_in(
                root,
                "cargo",
                args,
                &[("CARGO_TARGET_DIR", target), ("CARGO_HOME", home)],
                Duration::from_secs(budget),
            )?;
            Ok(())
        })
    };
    for step in steps(compile) {
        match step {
            Step::Fmt => {
                for args in crate::format_invocations(true) {
                    cargo("fmt", &args, 120)?;
                }
            }
            Step::Structure => checked("structure", &|root| {
                crate::policy::structure(root).map_err(|error| error.into())
            })?,
            Step::Architecture => checked("architecture", &|root| {
                crate::architecture::check_with_source(root, &source)
            })?,
            Step::Docs => checked("docs", &crate::gates::docs_check)?,
            Step::Clippy => cargo("clippy native", &clippy, 600)?,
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
