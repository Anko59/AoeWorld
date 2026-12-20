//! Compile latency: rewrite one line of the decision code and time the
//! incremental rebuild in each backend, then restore the file.
use crate::guest::{build_args, cargo, root};
use serde_json::{Value, json};
use std::time::Instant;

struct Case {
    name: &'static str,
    file: &'static str,
    /// The text the file ends with after revision `k`.
    edit: fn(&str, u32) -> String,
    args: Vec<String>,
}

fn revision(_: &str, k: u32) -> String {
    format!(
        "/// The compile-latency benchmark rewrites this one line and times the rebuild.\npub const REVISION: u32 = {k};\n"
    )
}

fn append(original: &str, k: u32) -> String {
    format!("{original}\n#[allow(dead_code)]\npub const BENCH_REVISION: u32 = {k};\n")
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| s.to_string()).collect()
}

fn time_build(args: &[String]) -> Result<f64, String> {
    let start = Instant::now();
    let status = cargo()
        .args(args)
        .env("CARGO_INCREMENTAL", "1")
        .env("RUSTC_WRAPPER", "")
        .env_remove("CARGO_BUILD_RUSTC_WRAPPER")
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("cargo {args:?}: {status}"));
    }
    Ok(start.elapsed().as_secs_f64())
}

fn run_case(case: &Case, reps: u32) -> Result<Value, String> {
    let path = root().join(case.file);
    let original = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let result: Result<Vec<f64>, String> = (|| {
        time_build(&case.args)?; // warm: dependencies and the unchanged crate
        let mut seconds = Vec::new();
        for k in 1..=reps {
            std::fs::write(&path, (case.edit)(&original, k)).map_err(|e| e.to_string())?;
            seconds.push(time_build(&case.args)?);
        }
        Ok(seconds)
    })();
    std::fs::write(&path, original).map_err(|e| e.to_string())?;
    let mut seconds: Vec<f64> = result?;
    let all = seconds.clone();
    seconds.sort_by(f64::total_cmp);
    Ok(
        json!({ "name": case.name, "edited_file": case.file, "median_seconds": seconds[seconds.len() / 2], "runs_seconds": all }),
    )
}

/// Time `reps` one-line edits in the decision crate (native and wasm) and in
/// the real candidate crate `aoe-ai` (native).
pub fn incremental(reps: u32) -> Result<Value, String> {
    let decide = "crates/ai-decide/src/revision.rs";
    let cases = [
        Case {
            name: "native: aoe-ai-decide (release, incremental)",
            file: decide,
            edit: revision,
            args: strings(&[
                "build",
                "--release",
                "--locked",
                "-p",
                "aoe-ai-decide",
                "--lib",
            ]),
        },
        Case {
            name: "wasm32: aoe-ai-decide (release, incremental)",
            file: decide,
            edit: revision,
            args: build_args(),
        },
        Case {
            name: "native: aoe-ai, the real candidate crate (release, incremental)",
            file: "crates/ai/src/candidate.rs",
            edit: append,
            args: strings(&["build", "--release", "--locked", "-p", "aoe-ai", "--lib"]),
        },
    ];
    let runs = cases
        .iter()
        .map(|c| run_case(c, reps))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::Array(runs))
}
