//! One game server that stays up while clients come and go, and its memory over time.
use super::{Result, git, rss_bytes};
use crate::{
    devserver::process::http_get_for,
    perf::{ClientResult, GameServer, Verdict},
};
use aoe_scenario::{Scenario, TARGET_DISTRIBUTED};
use serde::Serialize;
use serde_json::Value;
use std::{
    fs,
    net::SocketAddr,
    path::Path,
    time::{Duration, Instant},
};
use tokio::time::sleep;

/// How long the server may take to notice that everybody left.
const LEAVE_TIMEOUT: Duration = Duration::from_secs(20);
const HEALTH_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(clap::Args, Debug)]
pub struct Options {
    #[arg(long, default_value_t = 600)]
    seconds: u64,
    /// A workload of `aoe-scenario` by name.
    #[arg(long, default_value = TARGET_DISTRIBUTED.name)]
    scenario: String,
}

#[derive(Serialize)]
struct Report {
    version: u16,
    revision: String,
    dirty: bool,
    scenario: &'static str,
    workload_hash: String,
    requested_seconds: u64,
    elapsed_ms: u64,
    clients_connected: u64,
    encoded_bytes: u64,
    /// The first entry is the server before its first client.
    samples: Vec<Sample>,
    verdict: Verdict,
    failure: Option<String>,
}

/// The process after a wave of clients has left.
#[derive(Serialize)]
struct Sample {
    waves: u64,
    elapsed_ms: u64,
    /// Server and clients: they share this process.
    rss_bytes: u64,
    /// What the server says it keeps: sessions, worlds, snapshot and cache sizes.
    server: Value,
}

/// `gameplay_memory` of the server's health report. Blocks this thread only: the
/// server runs on the runtime's own threads.
fn server_memory(address: SocketAddr) -> Result<Value> {
    let body = http_get_for(address.port(), "/health", HEALTH_TIMEOUT)
        .ok_or("the server gave no health report")?;
    let mut health: Value = serde_json::from_str(&body)?;
    Ok(health["gameplay_memory"].take())
}

/// Waits until the server has let go of every session, then reads the memory.
async fn sample(address: SocketAddr, waves: u64, started: Instant) -> Result<Sample> {
    let left = Instant::now();
    loop {
        let server = server_memory(address)?;
        let sessions = server["sessions"]
            .as_u64()
            .ok_or("the health report counts no sessions")?;
        if sessions == 0 || left.elapsed() > LEAVE_TIMEOUT {
            return Ok(Sample {
                waves,
                elapsed_ms: started.elapsed().as_millis() as u64,
                rss_bytes: rss_bytes()?,
                server,
            });
        }
        sleep(Duration::from_millis(20)).await;
    }
}

/// What is wrong with a wave, if anything.
fn fault(scenario: Scenario, wave: &ClientResult, after: &Sample) -> Option<String> {
    let players = scenario.players;
    if wave.snapshots != players || wave.deltas != u64::from(players) * 2 {
        return Some(format!(
            "wave {}: {} of {players} clients got their view, {} ticks",
            after.waves, wave.snapshots, wave.deltas
        ));
    }
    let sessions = &after.server["sessions"];
    (sessions != 0).then(|| {
        format!(
            "wave {}: the server keeps {sessions} sessions after everybody left",
            after.waves
        )
    })
}

async fn soak(scenario: Scenario, duration: Duration, report: &mut Report) -> Result<()> {
    let server = GameServer::start(scenario).await?;
    let started = Instant::now();
    report
        .samples
        .push(sample(server.address, 0, started).await?);
    for waves in 1.. {
        let wave = server.visit().await?;
        let after = sample(server.address, waves, started).await?;
        report.clients_connected += u64::from(wave.snapshots);
        report.encoded_bytes += wave.bytes;
        report.elapsed_ms = after.elapsed_ms;
        report.failure = fault(scenario, &wave, &after);
        report.samples.push(after);
        if report.failure.is_some() {
            report.verdict = Verdict::Regression;
        }
        if report.failure.is_some() || started.elapsed() >= duration {
            break;
        }
    }
    Ok(())
}

/// The start, the end and eight points between them.
fn table(samples: &[Sample]) -> String {
    let mut text = "| Minute | Waves | Process memory (MiB) |\n|---|---|---|\n".to_owned();
    let last = samples.len().saturating_sub(1);
    let mut rows: Vec<usize> = (0..10).map(|row| row * last / 9).collect();
    rows.dedup();
    for sample in rows.into_iter().filter_map(|row| samples.get(row)) {
        text += &format!(
            "| {:.1} | {} | {} |\n",
            sample.elapsed_ms as f64 / 60_000.0,
            sample.waves,
            sample.rss_bytes / 1_048_576
        );
    }
    text
}

fn run_to(scenario: Scenario, seconds: u64, path: &Path) -> Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let mut report = Report {
        version: 1,
        revision: git(&["rev-parse", "HEAD"])?,
        dirty: !git(&["status", "--porcelain"])?.is_empty(),
        scenario: scenario.name,
        workload_hash: scenario.workload_hash(),
        requested_seconds: seconds,
        elapsed_ms: 0,
        clients_connected: 0,
        encoded_bytes: 0,
        samples: Vec::new(),
        verdict: Verdict::Pass,
        failure: None,
    };
    let duration = Duration::from_secs(seconds);
    if let Err(error) = runtime.block_on(soak(scenario, duration, &mut report)) {
        report.verdict = Verdict::Inconclusive;
        report.failure = Some(error.to_string());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, serde_json::to_vec_pretty(&report)?)?;
    let table = table(&report.samples);
    fs::write(
        path.with_extension("md"),
        format!(
            "# One game server while clients come and go\n\nRevision: `{}`; dirty: `{}`; workload: `{}`; verdict: `{:?}`.\n\n{} clients came and left, {} encoded bytes. The memory is that of the process, server and clients together, after each wave has left.\n\n{table}",
            report.revision,
            report.dirty,
            report.scenario,
            report.verdict,
            report.clients_connected,
            report.encoded_bytes,
        ),
    )?;
    println!("soak-game: {:?}\n{table}", report.verdict);
    match report.failure {
        Some(failure) => Err(failure.into()),
        None => Ok(()),
    }
}

pub fn run(options: Options) -> Result<()> {
    let scenario = aoe_scenario::named(&options.scenario)
        .ok_or_else(|| format!("no workload is named {}", options.scenario))?;
    run_to(
        scenario,
        options.seconds,
        Path::new("reports/perf/soak-game.json"),
    )
}

#[cfg(test)]
mod tests;
