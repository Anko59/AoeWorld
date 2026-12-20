//! Run both backends over the same fed states and build the JSON report.
use crate::NativeBot;
use crate::fixtures::{BOTS, encode, states};
use crate::wasm::{self, Runtime};
use serde_json::{Value, json};
use std::time::Instant;

fn resident_bytes() -> u64 {
    let statm = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
    statm
        .split_whitespace()
        .nth(1)
        .and_then(|p| p.parse::<u64>().ok())
        .unwrap_or(0)
        * 4096
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

fn summary(mut micros: Vec<f64>) -> Value {
    micros.sort_by(f64::total_cmp);
    json!({ "p50_us": percentile(&micros, 0.5), "p95_us": percentile(&micros, 0.95), "max_us": micros[micros.len() - 1], "samples": micros.len() })
}

/// What a misbehaving guest can and cannot do, each probed on a fresh bot.
pub fn isolation(runtime: &Runtime) -> Result<Value, String> {
    let spin = runtime.bot()?.call_misbehaving("misbehave_spin", 0);
    let mut hoarder = runtime.bot()?;
    let hoard = hoarder.call_misbehaving("misbehave_hoard", 4096);
    let memory_after = hoarder.memory_bytes();
    let healthy = runtime.bot()?.decide(&encode(&states(1, 64)[0], 0)).is_ok();
    Ok(json!({
        "imports": runtime.imports(),
        "fuel_cap_per_decision": wasm::FUEL_CAP,
        "infinite_loop": spin.err().unwrap_or_else(|| "NOT STOPPED".into()),
        "memory_cap_bytes": wasm::MEMORY_CAP,
        "memory_hoard_4096_mib": hoard.err().unwrap_or_else(|| "NOT STOPPED".into()),
        "memory_after_hoard_bytes": memory_after,
        "fresh_bot_still_decides": healthy,
    }))
}

pub fn measure(wasm_bytes: &[u8], ticks: usize, entities: usize) -> Result<Value, String> {
    let fixtures = states(ticks, entities);
    let start = Instant::now();
    let runtime = Runtime::compile(wasm_bytes)?;
    let module_compile_ms = start.elapsed().as_secs_f64() * 1e3;

    let rss_before = resident_bytes();
    let mut wasm_bots = (0..BOTS)
        .map(|_| runtime.bot())
        .collect::<Result<Vec<_>, _>>()?;
    let rss_wasm = resident_bytes().saturating_sub(rss_before);
    let before_native = resident_bytes();
    let mut native_bots: Vec<NativeBot> = (0..BOTS).map(|_| NativeBot).collect();
    let rss_native = resident_bytes().saturating_sub(before_native);

    let (mut native_us, mut wasm_us, mut fuel) = (Vec::new(), Vec::new(), Vec::new());
    let (mut identical, mut total, mut order_bytes) = (0usize, 0usize, 0usize);
    for state in &fixtures {
        for bot in 0..BOTS {
            let observation = encode(state, bot);
            let t = Instant::now();
            let native = native_bots[bot].decide(&observation)?;
            native_us.push(t.elapsed().as_secs_f64() * 1e6);
            let t = Instant::now();
            let guest = wasm_bots[bot].decide(&observation)?;
            wasm_us.push(t.elapsed().as_secs_f64() * 1e6);
            fuel.push(wasm_bots[bot].fuel_used as f64);
            total += 1;
            identical += usize::from(native == guest);
            order_bytes += native.len();
        }
    }
    let guest_memory: usize = wasm_bots.iter().map(|b| b.memory_bytes()).sum();
    fuel.sort_by(f64::total_cmp);
    Ok(json!({
        "bots": BOTS,
        "ticks": ticks,
        "entities_per_observation": entities,
        "observation_bytes": 12 + entities * 20,
        "mean_order_bytes": order_bytes / total,
        "decisions": total,
        "identical_decisions": identical,
        "native": summary(native_us),
        "wasm": summary(wasm_us),
        "wasm_fuel_per_decision": { "p50": percentile(&fuel, 0.5), "p95": percentile(&fuel, 0.95) },
        "module_compile_ms": module_compile_ms,
        "wasm_module_bytes": wasm_bytes.len(),
        "memory": {
            "wasm_linear_memory_bytes_per_bot": guest_memory / BOTS,
            "wasm_resident_growth_bytes_per_bot": rss_wasm / BOTS as u64,
            "native_resident_growth_bytes_per_bot": rss_native / BOTS as u64,
        },
        "isolation": isolation(&runtime)?,
    }))
}
