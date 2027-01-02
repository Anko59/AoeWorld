//! Instructions under Callgrind, one serial worker, for the scenes marked `cost`.
use super::{
    BoxError, Player, Who,
    ground::Fields,
    report::Cost,
    scene::Scene,
    trial::{self, Job},
};
use aoe_map::MapChunkGenerator;
use aoe_server::civilisations::Civilisations;
use gungraun::client_requests::callgrind;
use std::{collections::BTreeMap, ffi::CString, fs, path::Path, process::Command};

/// Each counted scene with each mind against today's or the scene's own opponent: its legs.
fn windows(scenes: &[Scene], minds: &[Who]) -> Vec<(usize, Who, Vec<Job>)> {
    let counted = scenes.iter().enumerate().filter(|(_, s)| s.cost);
    counted
        .flat_map(|(i, scene)| {
            minds.iter().map(move |&who| {
                let jobs = trial::jobs(i, scene, 0, 0, minds);
                let meets = |job: &Job| {
                    let (it, today) = (Player::Mind(who), Player::Mind(Who::Today));
                    if scene.duel() {
                        job.minds == [it, today] || job.minds == [today, it]
                    } else {
                        job.minds[0] == it
                    }
                };
                (i, who, jobs.into_iter().filter(meets).collect())
            })
        })
        .collect()
}

pub(super) fn sample(
    pool: &rayon::ThreadPool,
    source: &MapChunkGenerator,
    scenes: &[Scene],
    fields: &Fields,
    civilisations: Option<&Civilisations>,
    minds: &[Who],
    out: &Path,
) -> Result<(), BoxError> {
    let mut ticks = Vec::new();
    for (i, _, jobs) in windows(scenes, minds) {
        let tag = CString::new(format!("contest-{}!", ticks.len()))?;
        let scene = &scenes[i];
        let lived = pool.install(|| {
            let mut lived = 0;
            for job in jobs {
                lived += trial::run(
                    source,
                    &fields[&scene.ground][0],
                    scene,
                    job,
                    civilisations,
                    true,
                )?
                .soldier_ticks;
            }
            callgrind::dump_stats_at(tag.as_c_str());
            Ok::<u64, BoxError>(lived)
        })?;
        ticks.push(lived);
    }
    fs::write(out.join("ticks.json"), serde_json::to_vec(&ticks)?)?;
    Ok(())
}

pub(super) fn measure(out: &Path, scenes: &[Scene], minds: &[Who]) -> Result<Vec<Cost>, BoxError> {
    let scratch = out.join("callgrind");
    let _ = fs::remove_dir_all(&scratch);
    fs::create_dir_all(&scratch)?;
    let status = Command::new("valgrind")
        .args([
            "--tool=callgrind",
            "--instr-atstart=no",
            "--collect-atstart=yes",
        ])
        .arg(format!("--callgrind-out-file={}/cost", scratch.display()))
        .arg(std::env::current_exe()?)
        .arg("--profile")
        .args(minds.iter().flat_map(|who| ["--mind", who.name()]))
        .status()?;
    if !status.success() {
        return Err(format!("Callgrind exited with {status}").into());
    }
    let ticks: Vec<u64> = serde_json::from_slice(&fs::read(out.join("ticks.json"))?)?;
    let mut costs = vec![(0, 0); ticks.len()];
    for entry in fs::read_dir(&scratch)? {
        let bytes = fs::read(entry?.path())?;
        let text = String::from_utf8_lossy(&bytes);
        let window = text
            .lines()
            .filter(|line| line.starts_with("desc: Trigger:"))
            .find_map(|line| {
                line.split_once("contest-")?
                    .1
                    .split_once('!')?
                    .0
                    .parse::<usize>()
                    .ok()
            });
        if let Some(window) = window {
            let (all, own) = own_costs(&text);
            costs[window].0 += all;
            costs[window].1 += own;
        }
    }
    fs::remove_dir_all(&scratch)?;
    windows(scenes, minds)
        .into_iter()
        .zip(ticks.iter().zip(costs))
        .map(|((i, who, _), (&lived, (all, own)))| {
            // Without line tables no cost has a source file.
            if lived == 0 || own == 0 {
                return Err(format!("no count for {} with {}", scenes[i].kind, who.name()).into());
            }
            Ok(Cost {
                kind: scenes[i].kind.clone(),
                mind: who.name().to_owned(),
                game: all as f64 / lived as f64,
                captains: own as f64 / lived as f64,
            })
        })
        .collect()
}

/// All instructions of one Callgrind file, and those of the lines that are a Captain's: the
/// game's Captain code and this crate. The line after `calls=` repeats the cost of the callee.
pub(super) fn own_costs(text: &str) -> (u64, u64) {
    let columns = text
        .lines()
        .find_map(|line| line.strip_prefix("positions:"))
        .map_or(1, |rest| rest.split_whitespace().count().max(1));
    let mut files: BTreeMap<&str, bool> = BTreeMap::new();
    let (mut start, mut here, mut called) = (false, false, false);
    let (mut all, mut own) = (0, 0);
    for line in text.lines() {
        let named = ["fl=", "fi=", "fe=", "cfi=", "cfl="]
            .iter()
            .find_map(|prefix| Some((*prefix, line.strip_prefix(prefix)?.trim())));
        if let Some((prefix, rest)) = named {
            // `(id) path` names a file for the first time, `(id)` again.
            let (id, path) = rest.split_once(' ').unwrap_or((rest, ""));
            if !path.is_empty() {
                files.insert(
                    id,
                    path.contains("/economy/captain/")
                        || path.contains("/contest/src/")
                        || path.contains("/contest/captains/"),
                );
            }
            let captain = files.get(id).copied().unwrap_or(false);
            match prefix {
                "fl=" => (start, here) = (captain, captain),
                "fi=" | "fe=" => here = captain,
                _ => {}
            }
        } else if line.starts_with("fn=") {
            here = start;
        } else if line.starts_with("calls=") {
            called = true;
        } else if line.starts_with(|c: char| c.is_ascii_digit() || "+-*".contains(c)) {
            let cost = line
                .split_whitespace()
                .nth(columns)
                .and_then(|n| n.parse::<u64>().ok());
            if let Some(cost) = cost.filter(|_| !called) {
                all += cost;
                own += if here { cost } else { 0 };
            }
            called = false;
        }
    }
    (all, own)
}
