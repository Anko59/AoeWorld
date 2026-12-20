//! `ai-runtime-bench [--out FILE] [--ticks N] [--entities N] [--compile-reps N]`
use aoe_ai_runtime_bench::{compile, guest, report};
use serde_json::json;

fn number(args: &[String], flag: &str, default: usize) -> usize {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let wasm = guest::build()?;
    let mut result = report::measure(
        &wasm,
        number(&args, "--ticks", 200),
        number(&args, "--entities", 600),
    )?;
    let reps = number(&args, "--compile-reps", 3) as u32;
    result["compile_latency"] = if reps == 0 {
        json!(null)
    } else {
        compile::incremental(reps)?
    };
    let text = serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?;
    match args
        .iter()
        .position(|a| a == "--out")
        .and_then(|i| args.get(i + 1))
    {
        Some(path) => std::fs::write(path, text + "\n").map_err(|e| e.to_string()),
        None => {
            println!("{text}");
            Ok(())
        }
    }
}
