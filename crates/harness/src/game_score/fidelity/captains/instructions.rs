//! One Valgrind process, one serial worker and a named dump for each kind and pair.
use super::{BoxError, CANDIDATES, Field, KINDS, pair, pairs, trial};
use crate::game_score::profile::Costs;
use aoe_map::MapChunkGenerator;
use gungraun::client_requests::callgrind;
use std::{ffi::CString, fmt::Write, fs, path::Path, process::Command};

pub(super) fn sample(
    pool: &rayon::ThreadPool,
    source: &MapChunkGenerator,
    sets: &[Vec<Field>; 2],
    out: &Path,
) -> Result<(), BoxError> {
    let mut ticks = Vec::new();
    for kind in KINDS {
        let field = &sets[usize::from(kind == super::Kind::Passage)][0];
        for minds in pairs(CANDIDATES.len()) {
            let tag = CString::new(format!("contest-{}!", ticks.len()))?;
            let n = pool.install(|| {
                let mut n = 0;
                for job in pair(kind, 0, 0, minds) {
                    n += trial::run(source, field, job, true)
                        .map_err(|e| e.to_string())?
                        .soldier_ticks;
                }
                callgrind::dump_stats_at(tag.as_c_str());
                Ok::<u64, String>(n)
            })?;
            ticks.push(n);
        }
    }
    fs::write(out.join("ticks.json"), serde_json::to_vec(&ticks)?)?;
    Ok(())
}

pub(super) fn measure(out: &Path, table: &mut String) -> Result<(), BoxError> {
    let scratch = tempfile::tempdir_in(out)?;
    let status = Command::new("valgrind")
        .args([
            "--tool=callgrind",
            "--instr-atstart=no",
            "--collect-atstart=yes",
            &format!("--callgrind-out-file={}/cost", scratch.path().display()),
        ])
        .arg(std::env::current_exe()?)
        .args(["captains-bench", "--profile"])
        .status()?;
    if !status.success() {
        return Err(format!("Callgrind exited with {status}").into());
    }
    let ticks: Vec<u64> = serde_json::from_slice(&fs::read(out.join("ticks.json"))?)?;
    let mut costs = vec![Costs::default(); ticks.len()];
    for entry in fs::read_dir(scratch.path())? {
        let bytes = fs::read(entry?.path())?;
        let text = String::from_utf8_lossy(&bytes);
        if let Some(i) = text
            .lines()
            .filter(|l| l.starts_with("desc: Trigger:"))
            .find_map(|line| {
                line.split_once("contest-")?
                    .1
                    .split_once('!')?
                    .0
                    .parse::<usize>()
                    .ok()
            })
        {
            costs[i].add(&text);
        }
    }
    let mut result = String::from(
        "## Instructions per living soldier-tick\n\nBoth seats together, first field and draw, both directions, seconds 0 and 16 plus ambush and interruption orders. Delta from Today v Today.\n\n| Kind | Pair | Mind | Game total | Delta | Routes | Movement | Combat |\n|---|---|---:|---:|---:|---:|---:|---:|\n",
    );
    let pairs = pairs(CANDIDATES.len());
    for (k, kind) in KINDS.iter().enumerate() {
        let mut baseline = 0.;
        for (m, pair) in pairs.iter().enumerate() {
            let i = k * pairs.len() + m;
            let p = costs[i]
                .contest()
                .ok_or_else(|| format!("missing profile {i} or line tables"))?
                .phases;
            if ticks[i] == 0 {
                return Err("no living soldiers".into());
            }
            let per = |v: u64| v as f64 / ticks[i] as f64;
            let total = per(costs[i].total);
            if m == 0 {
                baseline = total;
            }
            writeln!(
                result,
                "| {kind:?} | {:?} v {:?} | {:.0} | {total:.0} | {:+.0} | {:.0} | {:.0} | {:.0} |",
                pair[0],
                pair[1],
                per(p.get("mind").copied().unwrap_or_default()),
                total - baseline,
                per(p["route_serving"] + p["route_search"]),
                per(p["movement"]),
                per(p["combat"])
            )?;
        }
    }
    println!("{result}");
    table.push_str(&result);
    Ok(())
}
