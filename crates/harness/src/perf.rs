//! Synthetic performance evidence. Timing is informational on shared hosts.
use aoe_core::{Region, TileRect, WorldConfig};
use aoe_scenario::{
    POPULATION_8K, POPULATION_32K, POPULATION_64K, POPULATION_128K, SMOKE, SPARSE_LARGE,
    SPARSE_SMALL, Scenario, TARGET_DISTRIBUTED, TARGET_HOTSPOT,
};
use aoe_simulation::GameWorld;
use serde::Serialize;
use std::{error::Error, fs, process::Command, time::Instant};

mod late_game;
#[path = "perf/network.rs"]
mod network;
pub(crate) use network::{ClientResult, gameplay_network, network, receive, send};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Verdict {
    Pass,
    Regression,
    Unbaselined,
    Inconclusive,
}

#[derive(Debug, Serialize)]
pub struct Comparison {
    pub metric: String,
    pub observed: Option<u64>,
    pub baseline: Option<u64>,
    pub threshold_percent: u8,
    pub verdict: Verdict,
    /// Why a passing row deserves attention (a warning, creep, a refresh).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// WASM bytes are a trend, not a budget: every run reports them against the
/// baseline and only a jump of more than this percent blocks. Instruction
/// counts are tighter (`perf_micro`).
pub const THRESHOLD_PERCENT: u8 = 25;

/// `actual` exceeds `reference` by more than `percent`.
pub fn over(actual: u64, reference: u64, percent: u8) -> bool {
    u128::from(actual) * 100 > u128::from(reference) * u128::from(100 + u16::from(percent))
}

/// The smallest observed value [`over`] flags at `percent`.
pub fn floor_at(reference: u64, percent: u8) -> u64 {
    let scaled = u128::from(reference) * u128::from(100 + u16::from(percent));
    (scaled / 100 + 1) as u64
}

/// The smallest observed value the WASM gate calls a regression: the cap a
/// gate compares against, derived from the same threshold as the verdict.
pub fn regression_floor(reference: u64) -> u64 {
    floor_at(reference, THRESHOLD_PERCENT)
}

pub fn compare(metric: &str, observed: Option<u64>, baseline: Option<u64>) -> Comparison {
    compare_at(metric, observed, baseline, THRESHOLD_PERCENT)
}

pub fn compare_at(
    metric: &str,
    observed: Option<u64>,
    baseline: Option<u64>,
    percent: u8,
) -> Comparison {
    let verdict = match (observed, baseline) {
        (None, _) => Verdict::Inconclusive,
        (Some(_), None) => Verdict::Unbaselined,
        (Some(actual), Some(reference)) if over(actual, reference, percent) => Verdict::Regression,
        _ => Verdict::Pass,
    };
    Comparison {
        metric: metric.to_owned(),
        observed,
        baseline,
        threshold_percent: percent,
        verdict,
        note: None,
    }
}

#[derive(Debug, Serialize)]
struct WorkloadResult {
    scenario: String,
    seed: u64,
    workload_hash: String,
    total_entities: u32,
    active_entities: u32,
    resident_entities: u32,
    replicated_entities: u64,
    max_visible_entities: usize,
    loaded_chunks: usize,
    query_visited_chunks: u32,
    query_candidates: u32,
    clients_expected: u16,
    clients_connected: u16,
    snapshots: u16,
    deltas: u64,
    encoded_bytes: u64,
    tick_duration_ns: Vec<u64>,
    phases: std::collections::BTreeMap<String, late_game::Series>,
    late_game_runs: Vec<late_game::Run>,
    elapsed_ms: u64,
    verdict: Verdict,
}

#[derive(Debug, Serialize)]
pub struct Report {
    version: u16,
    revision: String,
    dirty: bool,
    environment: Environment,
    workloads: Vec<WorkloadResult>,
    comparisons: Vec<Comparison>,
    /// Workload hashes the instruction counts were measured with.
    instruction_workloads: std::collections::BTreeMap<String, String>,
    notes: Vec<String>,
    hardware_qualification: &'static str,
    verdict: Verdict,
}

#[derive(Debug, Serialize)]
struct Environment {
    os: &'static str,
    architecture: &'static str,
    rustc: String,
    dedicated_hardware: bool,
    available_parallelism: usize,
}

fn git(args: &[&str]) -> String {
    Command::new("git")
        .args(args)
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .unwrap_or_else(|| "unknown".to_owned())
}

fn rustc_version() -> String {
    Command::new("rustc")
        .arg("--version")
        .output()
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .unwrap_or_else(|| "unknown".to_owned())
}

pub(crate) fn region(scenario: Scenario, client: u16) -> Region {
    if scenario.hotspot_entities > 0 && client == 0 {
        return Region {
            x: 0,
            y: 0,
            width: 128,
            height: 128,
        };
    }
    let span = scenario.active_extent - 256;
    Region {
        x: (i32::from(client) * 157) % span,
        y: (i32::from(client) * 263) % span,
        width: 256,
        height: 256,
    }
}

struct OfflineResult {
    world: GameWorld,
    tick_duration_ns: Vec<u64>,
    visited_chunks: u32,
    candidates: u32,
    visible: usize,
}

fn offline(scenario: Scenario) -> Result<OfflineResult, Box<dyn Error>> {
    let config = WorldConfig {
        width_tiles: scenario.world_size,
        height_tiles: scenario.world_size,
        seed: scenario.seed,
        ..WorldConfig::default()
    };
    let mut world = GameWorld::with_population_in_extent(
        config,
        scenario.entities,
        scenario.hotspot_entities,
        scenario.players,
        scenario.active_extent,
    )?;
    if world.unit_count() != scenario.entities as usize {
        return Err("population mismatch".into());
    }
    let moving = world
        .units()
        .take((scenario.entities as usize / 100).min(512))
        .map(|unit| (unit.id, unit.position))
        .collect::<Vec<_>>();
    for (id, position) in moving {
        let destination = aoe_core::WorldPosition::new(
            position.x.saturating_add(4_096),
            position.y.saturating_add(2_048),
        );
        let _ = world.issue_move(id, destination);
    }
    let mut tick_duration_ns = Vec::new();
    for _ in 0..4 {
        let start = Instant::now();
        world.advance();
        tick_duration_ns.push(start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64);
    }
    let requested = region(scenario, 0);
    let (visible, stats) = world.query(TileRect::from_xywh(
        requested.x,
        requested.y,
        i32::from(requested.width),
        i32::from(requested.height),
    ));
    if scenario.hotspot_entities > 0 && visible.len() < scenario.hotspot_entities as usize {
        return Err("hotspot visibility fell below workload definition".into());
    }
    Ok(OfflineResult {
        world,
        tick_duration_ns,
        visited_chunks: stats.visited_chunks,
        candidates: stats.candidate_units,
        visible: visible.len(),
    })
}

/// Keep a focused check/profile/instruction sequence in its admitted heavy
/// slot. Child Make targets inherit the validated ticket and CPU allowance.
pub fn late_game(check: bool, instructions: bool, work_sleep: bool) -> Result<(), Box<dyn Error>> {
    late_game::WORK_SLEEP.store(work_sleep, std::sync::atomic::Ordering::Relaxed);
    if check {
        for (package, filter) in [
            ("aoe-simulation", "test(game_world)"),
            ("aoe-server", "test(gameplay)"),
        ] {
            crate::process::run(
                "make",
                &[
                    "test-native-focused",
                    &format!("AOE_NATIVE_TEST_PACKAGE={package}"),
                    &format!("AOE_NATIVE_TEST_FILTER={filter}"),
                ],
                std::time::Duration::from_secs(1_200),
            )?;
        }
        for (target, filter) in [
            ("test-harness-focused", "perf"),
            ("test-harness-focused", "jobs::tests"),
        ] {
            crate::process::run(
                "make",
                &[target, &format!("HARNESS_TEST_FILTER={filter}")],
                std::time::Duration::from_secs(1_200),
            )?;
        }
    }
    run("late-game")?;
    if instructions {
        crate::process::run(
            "make",
            &["perf-instructions"],
            std::time::Duration::from_secs(1_800),
        )?;
    }
    Ok(())
}

pub fn run(mode: &str) -> Result<(), Box<dyn Error>> {
    let size_only =
        mode == "ci" && crate::perf_size::scope_is_size(std::env::var("AOE_PERF_SCOPE").ok())?;
    let scenarios: &[Scenario] = match mode {
        "late-game" => &[],
        "smoke" => &[SMOKE],
        "ci" if size_only => &[],
        "ci" => &[SMOKE, TARGET_DISTRIBUTED, TARGET_HOTSPOT],
        "full" => &[
            SMOKE,
            TARGET_DISTRIBUTED,
            TARGET_HOTSPOT,
            POPULATION_8K,
            POPULATION_32K,
            POPULATION_64K,
            POPULATION_128K,
            SPARSE_SMALL,
            SPARSE_LARGE,
        ],
        _ => return Err("invalid performance mode".into()),
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let mut workloads = Vec::new();
    // The late-game workload takes three runs of about nine minutes each. CI
    // measures it in target-performance (`ci`); the smoke gate checks the
    // network smoke scenario only, so it no longer repeats those 28 minutes.
    if mode != "smoke" && !size_only {
        workloads.push(late_game::measure()?);
    }
    let mut comparisons = Vec::new();
    let mut notes = Vec::new();
    if size_only {
        notes.push(crate::perf_size::SIZE_ONLY_NOTE.to_owned());
    }
    for scenario in scenarios {
        let start = Instant::now();
        let offline = offline(*scenario)?;
        let connection = runtime.block_on(gameplay_network(*scenario))?;
        if connection.snapshots != scenario.players
            || connection.deltas != u64::from(scenario.players) * 2
        {
            return Err(format!("{} did not exercise all clients", scenario.name).into());
        }
        if scenario.hotspot_entities > 0 && connection.visible < scenario.hotspot_entities as usize
        {
            return Err("network hotspot was not observed".into());
        }
        let result = WorkloadResult {
            scenario: scenario.name.to_owned(),
            seed: scenario.seed.0,
            workload_hash: scenario.workload_hash(),
            total_entities: scenario.entities,
            active_entities: scenario.entities,
            resident_entities: offline.world.unit_count() as u32,
            replicated_entities: connection.replicated,
            max_visible_entities: offline.visible.max(connection.visible),
            loaded_chunks: offline.world.occupied_chunk_count(),
            query_visited_chunks: offline.visited_chunks,
            query_candidates: offline.candidates,
            clients_expected: scenario.players,
            clients_connected: connection.snapshots,
            snapshots: connection.snapshots,
            deltas: connection.deltas,
            encoded_bytes: connection.bytes,
            tick_duration_ns: offline.tick_duration_ns,
            phases: Default::default(),
            late_game_runs: Vec::new(),
            elapsed_ms: start.elapsed().as_millis() as u64,
            verdict: Verdict::Pass,
        };
        println!(
            "{}: {} clients, {} entities, {} max visible, {} bytes",
            result.scenario,
            result.clients_connected,
            result.total_entities,
            result.max_visible_entities,
            result.encoded_bytes
        );
        workloads.push(result);
    }
    if mode == "full" {
        let small = workloads
            .iter()
            .find(|result| result.scenario == "sparse-small")
            .ok_or("sparse-small workload missing")?;
        let large = workloads
            .iter()
            .find(|result| result.scenario == "sparse-large")
            .ok_or("sparse-large workload missing")?;
        if small.loaded_chunks != large.loaded_chunks
            || small.query_visited_chunks != large.query_visited_chunks
            || small.query_candidates != large.query_candidates
        {
            return Err("empty-map scaling assertion failed".into());
        }
    }
    if matches!(mode, "ci" | "full") {
        if !size_only {
            match crate::perf_micro::comparisons() {
                Ok((results, reference_notes)) => {
                    comparisons.extend(results);
                    notes.extend(reference_notes);
                }
                Err(error) => {
                    notes.push(format!("instruction measurements unavailable: {error}"));
                    comparisons.push(compare("instructions", None, Some(1)));
                }
            }
        }
        match crate::perf_size::comparison() {
            Ok(result) => comparisons.push(result),
            Err(error) => {
                notes.push(format!("optimized WASM measurement unavailable: {error}"));
                comparisons.push(compare("optimized_gzip_wasm_bytes", None, Some(1)));
            }
        }
    }
    for item in &comparisons {
        if let Some(note) = &item.note {
            notes.push(format!("{}: {note}", item.metric));
        }
    }
    let verdict = if comparisons
        .iter()
        .any(|item| item.verdict == Verdict::Regression)
    {
        Verdict::Regression
    } else if comparisons
        .iter()
        .any(|item| item.verdict == Verdict::Inconclusive)
    {
        Verdict::Inconclusive
    } else if comparisons
        .iter()
        .any(|item| item.verdict == Verdict::Unbaselined)
    {
        Verdict::Unbaselined
    } else {
        Verdict::Pass
    };
    let report = Report {
        version: 1,
        revision: git(&["rev-parse", "HEAD"]),
        dirty: !git(&["status", "--porcelain"]).is_empty(),
        environment: Environment {
            os: std::env::consts::OS,
            architecture: std::env::consts::ARCH,
            rustc: rustc_version(),
            dedicated_hardware: false,
            available_parallelism: std::thread::available_parallelism().map_or(1, |n| n.get()),
        },
        workloads,
        comparisons,
        instruction_workloads: crate::perf_micro::dev::identity(),
        notes,
        hardware_qualification: "NOT_ESTABLISHED",
        verdict,
    };
    fs::create_dir_all("reports/perf")?;
    let json = serde_json::to_vec_pretty(&report)?;
    fs::write(format!("reports/perf/{mode}.json"), json)?;
    fs::write(format!("reports/perf/{mode}.md"), summary(&report))?;
    print!("{}", comparison_summary(&report.comparisons));
    for note in &report.notes {
        println!("note: {note}");
    }
    println!("report: reports/perf/{mode}.json ({:?})", report.verdict);
    if matches!(mode, "ci" | "full") && verdict != Verdict::Pass {
        return Err(format!("required performance comparisons are {verdict:?}").into());
    }
    Ok(())
}

fn summary(report: &Report) -> String {
    let mut text = format!(
        "# Synthetic performance report\n\nRevision: `{}`; dirty: `{}`; verdict: `{:?}`.\n\n| Scenario | Entities | Clients | Max visible | Chunks | Bytes |\n|---|---:|---:|---:|---:|---:|\n",
        report.revision, report.dirty, report.verdict
    );
    for item in &report.workloads {
        text.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            item.scenario,
            item.total_entities,
            item.clients_connected,
            item.max_visible_entities,
            item.loaded_chunks,
            item.encoded_bytes
        ));
    }
    for workload in &report.workloads {
        text.push_str(&late_game::summary(workload));
    }
    text.push('\n');
    text.push_str(&comparison_summary(&report.comparisons));
    text.push_str("\nHardware qualification: not established. Tick timing is informational on shared hardware.\n");
    text
}

fn comparison_summary(comparisons: &[Comparison]) -> String {
    let mut text = String::new();
    if comparisons.is_empty() {
        return text;
    }
    text.push_str(
        "| Metric | Observed | Baseline | Allowance | Verdict |\n|---|---:|---:|---:|---|\n",
    );
    for item in comparisons {
        let value = |sample: Option<u64>| {
            sample.map_or_else(|| "unavailable".to_owned(), |value| value.to_string())
        };
        text.push_str(&format!(
            "| {} | {} | {} | {}% | {:?} |\n",
            item.metric,
            value(item.observed),
            value(item.baseline),
            item.threshold_percent,
            item.verdict,
        ));
    }
    text
}

#[cfg(test)]
mod tests;
