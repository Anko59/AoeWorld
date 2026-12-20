//! `make ai-budgets` (#2408): what one game of each start costs the machine, before any
//! selection run is sized. Per start, child processes of `ai-games` play a native slice (pace and
//! peak memory), a short native slice and the same slice under Callgrind (instructions and the
//! slowdown over native pace). The report says how many games fit at once and the paired sample
//! rate. Slices are scaled up to 30 game minutes; a slice is the opening of the game, so the
//! scaled wall time is an estimate and the report says so.
mod math;
pub(super) mod probe;
#[cfg(test)]
mod tests;

use super::{BoxError, Options};
use clap::Args;
use math::{GAME_TICKS, Machine, Parallel, Probe};
use serde::Serialize;
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

/// Memory kept free for the rest of the machine, in MiB (#2316).
const RESERVE_MIB: f64 = 3.0 * 1024.0;

#[derive(Args, Debug, Clone, Default)]
pub struct Budgets {
    /// Measure the three runner budgets (waste game, 50-seat cut, late stage) and write a report.
    #[arg(long, requires_all = ["budget_world", "budget_stage"])]
    budgets: bool,
    /// The 10k world package <hash>.json for the river20 and ffa50 cuts.
    #[arg(long)]
    budget_world: Option<PathBuf>,
    /// The late stage list (tick 216,000); its map package is read from --packages.
    #[arg(long)]
    budget_stage: Option<PathBuf>,
    /// Ticks of the native slice that sets pace and memory (default 2 game minutes).
    #[arg(long, default_value_t = 1200)]
    budget_ticks: u64,
    /// Ticks of the slice played natively and under Callgrind for the multiplier.
    #[arg(long, default_value_t = 100)]
    budget_counted_ticks: u64,
    #[arg(long, default_value = "reports/perf/ai-budgets.json")]
    budget_report: PathBuf,
    /// Child mode: write the play window's timing and memory here.
    #[arg(long, hide = true)]
    probe_report: Option<PathBuf>,
}

impl Budgets {
    pub(super) fn enabled(&self) -> bool {
        self.budgets
    }
    pub(super) fn probing(&self) -> bool {
        self.probe_report.is_some()
    }
    pub(super) fn probe_path(&self) -> Option<&Path> {
        self.probe_report.as_deref()
    }
}

struct Start {
    name: &'static str,
    args: Vec<OsString>,
}

fn starts(options: &Options) -> Result<Vec<Start>, BoxError> {
    let b = &options.budgets;
    let world = b
        .budget_world
        .as_ref()
        .ok_or("--budget-world is required")?;
    let stage = b
        .budget_stage
        .as_ref()
        .ok_or("--budget-stage is required")?;
    let cut = |cut: &str| -> Vec<OsString> {
        [
            "--source-package".as_ref(),
            world.as_os_str(),
            "--cut".as_ref(),
            cut.as_ref(),
        ]
        .map(OsString::from)
        .to_vec()
    };
    let late = [
        "--stage-list".as_ref(),
        stage.as_os_str(),
        "--packages".as_ref(),
        options.packages.as_os_str(),
    ]
    .map(OsString::from)
    .to_vec();
    Ok(vec![
        Start {
            name: "waste_river20",
            args: cut("river20"),
        },
        Start {
            name: "ffa50",
            args: cut("ffa50"),
        },
        Start {
            name: "late_stage_99",
            args: late,
        },
    ])
}

fn meminfo_mib(field: &str) -> Result<f64, BoxError> {
    let text = fs::read_to_string("/proc/meminfo")?;
    let kib: f64 = text
        .lines()
        .find_map(|l| {
            l.strip_prefix(field)?
                .trim()
                .strip_suffix("kB")?
                .trim()
                .parse()
                .ok()
        })
        .ok_or("meminfo field missing")?;
    Ok(kib / 1024.0)
}

fn child_args(
    start: &Start,
    ticks: u64,
    dir: &Path,
    tag: &str,
) -> (Vec<OsString>, PathBuf, PathBuf) {
    let out = dir.join(format!("{tag}.jsonl"));
    let probe = dir.join(format!("{tag}.probe.json"));
    let mut args = vec![OsString::from("ai-games")];
    args.extend(start.args.iter().cloned());
    for (flag, value) in [
        ("--games", "1".to_string()),
        ("--workers", "1".to_string()),
        ("--ticks", ticks.to_string()),
        ("--sample-ticks", ticks.to_string()),
    ] {
        args.extend([flag.into(), value.into()]);
    }
    args.extend([
        "--out".into(),
        out.clone().into(),
        "--probe-report".into(),
        probe.clone().into(),
    ]);
    (args, out, probe)
}

/// The seats of the game the child played (the stage's seat count is only known there).
fn seats(out: &Path) -> Result<usize, BoxError> {
    let line = fs::read_to_string(out)?;
    let value: serde_json::Value =
        serde_json::from_str(line.lines().next().ok_or("no game line")?)?;
    Ok(value["seats"].as_u64().ok_or("game line has no seats")? as usize)
}

fn native(start: &Start, ticks: u64, dir: &Path, tag: &str) -> Result<(Probe, usize), BoxError> {
    let free = meminfo_mib("MemAvailable:")?;
    if free < RESERVE_MIB {
        return Err(format!(
            "MemAvailable {free:.0} MiB is under the {RESERVE_MIB:.0} MiB reserve"
        )
        .into());
    }
    let (args, out, probe) = child_args(start, ticks, dir, tag);
    let began = Instant::now();
    let status = Command::new(std::env::current_exe()?)
        .args(&args)
        .status()?;
    if !status.success() {
        return Err(format!("{} {tag} child failed: {status}", start.name).into());
    }
    eprintln!(
        "{} {tag}: {:.0} s wall (setup included)",
        start.name,
        began.elapsed().as_secs_f64()
    );
    Ok((serde_json::from_slice(&fs::read(probe)?)?, seats(&out)?))
}

/// Callgrind total Ir of the play window and the window's wall time under Valgrind.
fn counted(start: &Start, ticks: u64, dir: &Path, tag: &str) -> Result<(u64, Probe), BoxError> {
    let (args, _out, probe) = child_args(start, ticks, dir, tag);
    let profile = dir.join(format!("{tag}.callgrind"));
    let mut cmd = Command::new("valgrind");
    cmd.args([
        "--tool=callgrind",
        "--instr-atstart=no",
        "--collect-atstart=no",
    ])
    .arg(format!("--callgrind-out-file={}", profile.display()))
    .arg(std::env::current_exe()?)
    .args(&args);
    let status = cmd.status()?;
    if !status.success() {
        return Err(format!("{} {tag} callgrind child failed: {status}", start.name).into());
    }
    let data = crate::perf_scale::callgrind::parse(&fs::read_to_string(&profile)?)?;
    let index = data
        .events
        .iter()
        .position(|e| e == "Ir")
        .ok_or("missing Ir")?;
    let ir = data
        .totals
        .get(index)
        .copied()
        .filter(|n| *n > 0)
        .ok_or("no counted instructions")?;
    Ok((ir, serde_json::from_slice(&fs::read(probe)?)?))
}

#[derive(Serialize)]
pub(super) struct StartReport {
    pub name: String,
    pub seats: usize,
    pub slice_ticks: u64,
    pub counted_ticks: u64,
    pub native_ticks_per_s: f64,
    /// 30 game minutes at the slice's pace (an estimate: the slice is the opening).
    pub game_wall_s: f64,
    pub peak_rss_mib: f64,
    pub rss_at_play_start_mib: f64,
    pub peak_mib_per_seat: f64,
    pub growth_mib_per_seat: f64,
    pub instructions_per_tick: f64,
    pub callgrind_multiplier: f64,
    /// 30 game minutes under Callgrind at that multiplier.
    pub counted_game_wall_s: f64,
    pub parallel: Parallel,
    pub paired_per_hour: f64,
}

#[derive(Serialize)]
pub(super) struct Report {
    pub revision: String,
    pub machine: Machine,
    pub game_ticks: u64,
    pub starts: Vec<StartReport>,
}

pub(super) fn assemble(
    name: &str,
    seats: usize,
    slice: &Probe,
    native_short: &Probe,
    ir: u64,
    counted: &Probe,
    machine: &Machine,
) -> StartReport {
    let peak = math::mib(slice.peak_rss_kib);
    let game_wall_s = math::full_game_seconds(slice);
    let multiplier = math::multiplier(counted.play_ms, native_short.play_ms);
    let parallel = machine.parallel(peak, 1);
    let seats_f = seats.max(1) as f64;
    StartReport {
        name: name.to_owned(),
        seats,
        slice_ticks: slice.ticks,
        counted_ticks: counted.ticks,
        native_ticks_per_s: slice.ticks as f64 / (slice.play_ms / 1000.0),
        game_wall_s,
        peak_rss_mib: peak,
        rss_at_play_start_mib: math::mib(slice.rss_at_play_start_kib),
        peak_mib_per_seat: peak / seats_f,
        growth_mib_per_seat: (peak - math::mib(slice.rss_at_play_start_kib)) / seats_f,
        instructions_per_tick: ir as f64 / counted.ticks.max(1) as f64,
        callgrind_multiplier: multiplier,
        counted_game_wall_s: game_wall_s * multiplier,
        parallel,
        paired_per_hour: math::pairs_per_hour(parallel.games, game_wall_s),
    }
}

pub(super) fn table(report: &Report) -> String {
    let mut out = format!(
        "ai-budgets at {} ({} cores, {:.0} MiB, {:.0} MiB kept free; {} ticks = 30 game minutes)\n",
        report.revision,
        report.machine.cores,
        report.machine.memory_mib,
        report.machine.reserve_mib,
        GAME_TICKS
    );
    out += "start            seats  ticks/s  30min wall  peak MiB  MiB/seat  Ir/tick   x native  counted 30min  parallel (mem/cpu)  pairs/h\n";
    for s in &report.starts {
        out += &format!(
            "{:<16} {:>5} {:>8.2} {:>9.0}s {:>9.0} {:>9.1} {:>9.3e} {:>9.2} {:>13.0}s {:>9} ({}/{}) {:>11.1}\n",
            s.name,
            s.seats,
            s.native_ticks_per_s,
            s.game_wall_s,
            s.peak_rss_mib,
            s.peak_mib_per_seat,
            s.instructions_per_tick,
            s.callgrind_multiplier,
            s.counted_game_wall_s,
            s.parallel.games,
            s.parallel.by_memory,
            s.parallel.by_cpu,
            s.paired_per_hour
        );
    }
    out
}

fn revision() -> String {
    Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_else(|| "unknown".into())
}

pub(super) fn run(options: &Options) -> Result<(), BoxError> {
    let b = &options.budgets;
    let machine = Machine {
        cores: std::thread::available_parallelism()?.get(),
        memory_mib: meminfo_mib("MemTotal:")?,
        reserve_mib: RESERVE_MIB,
    };
    let dir = tempfile::tempdir()?;
    let mut starts_out = Vec::new();
    for start in starts(options)? {
        // One game at a time: the memory of a start is measured alone.
        let (slice, seats) = native(
            &start,
            b.budget_ticks,
            dir.path(),
            &format!("{}-slice", start.name),
        )?;
        let (short, _) = native(
            &start,
            b.budget_counted_ticks,
            dir.path(),
            &format!("{}-short", start.name),
        )?;
        let (ir, under) = counted(
            &start,
            b.budget_counted_ticks,
            dir.path(),
            &format!("{}-counted", start.name),
        )?;
        starts_out.push(assemble(
            start.name, seats, &slice, &short, ir, &under, &machine,
        ));
    }
    let report = Report {
        revision: revision(),
        machine,
        game_ticks: GAME_TICKS,
        starts: starts_out,
    };
    if let Some(parent) = b.budget_report.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&b.budget_report, serde_json::to_vec_pretty(&report)?)?;
    print!("{}", table(&report));
    eprintln!(
        "ai-budgets: report written to {}",
        b.budget_report.display()
    );
    Ok(())
}
