//! A single proposed change. Both executables play identical inputs.
//! The confirmation draw is made only after the trial passes.
use super::*;
use serde_json::Value;
use std::{io::Read, process::Command};

pub(super) fn partition<T>(
    options: &Options,
    sources: &mut Vec<T>,
    run: u64,
    mix: &mut Mix,
) -> Result<u64, BoxError> {
    let Some(split) = options.split else {
        return Ok(mix.draw());
    };
    let order = shuffled(sources.len(), run ^ split);
    let mut reserved = vec![false; sources.len()];
    for &i in order.iter().step_by(2) {
        reserved[i] = true;
    }
    let mut flags = reserved.into_iter();
    sources.retain(|_| flags.next() == Some(options.holdout));
    if sources.len() < 2 {
        return Err("at least two distinct starts needed per round".into());
    }
    Ok(options.seed)
}

fn random() -> Result<u64, BoxError> {
    let mut bytes = [0; 8];
    fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(u64::from_le_bytes(bytes))
}

#[derive(Eq, PartialEq, Ord, PartialOrd)]
struct Measure {
    id: String,
    draws: u64,
    coverage: Vec<(usize, u64)>,
}
type Scores = BTreeMap<String, BTreeMap<Measure, f64>>;

fn scores(report: &Value) -> Result<Scores, BoxError> {
    let mut scores = Scores::new();
    for row in report["scenarios"].as_array().ok_or("no scenarios")? {
        let kind = row["kind"].as_str().ok_or("no kind")?;
        let mut metrics = BTreeMap::new();
        for f in row["figures"].as_array().ok_or("no figures")? {
            if f["main"] != true || f["draws"].as_u64().unwrap_or_default() < 2 {
                continue;
            }
            let a = f["watched"]["mean"].as_f64().ok_or("no watched value")?;
            let b = f["unwatched"]["mean"]
                .as_f64()
                .ok_or("no unwatched value")?;
            let scale = a.abs() + b.abs();
            metrics.insert(
                Measure {
                    id: f["id"].as_str().ok_or("no figure name")?.into(),
                    draws: f["draws"].as_u64().ok_or("no draw count")?,
                    coverage: serde_json::from_value(f["coverage"].clone())?,
                },
                if scale == 0.0 {
                    0.0
                } else {
                    (a - b).abs() / scale
                },
            );
        }
        if !metrics.is_empty() {
            scores.insert(kind.into(), metrics);
        }
    }
    if scores.is_empty() {
        return Err("no main measure spans two independent draws".into());
    }
    Ok(scores)
}

pub(super) fn improvement(base: &Value, candidate: &Value) -> Result<f64, BoxError> {
    if base["draw"].as_str().is_none_or(str::is_empty) || base["draw"] != candidate["draw"] {
        return Err("draws differ".into());
    }
    let (a, b) = (scores(base)?, scores(candidate)?);
    if a.keys().ne(b.keys()) {
        return Err("coverage of kinds changed".into());
    }
    let mut total = 0.0;
    for (kind, before) in &a {
        let after = &b[kind];
        if before.keys().ne(after.keys()) {
            return Err(format!("coverage changed for {kind}").into());
        }
        total += before.iter().map(|(id, old)| old - after[id]).sum::<f64>() / before.len() as f64;
    }
    Ok(total / a.len() as f64)
}

pub(in crate::game_score::fidelity) fn challenge(options: &Options) -> Result<(), BoxError> {
    fs::create_dir_all(&options.out)?;
    // A rerun which fails before scoring must never leave a prior acceptance.
    fs::write(options.out.join("verdict.json"), br#"{"accepted":false}"#)?;
    let candidate = options
        .candidate
        .as_ref()
        .ok_or("missing candidate")?
        .canonicalize()?;
    let base = std::env::current_exe()?;
    let night = options.nightly.as_ref().ok_or("missing night")?;
    let digest = || -> Result<_, BoxError> {
        Ok((
            blake3::hash(&fs::read(&candidate)?),
            blake3::hash(&fs::read(&base)?),
            blake3::hash(&fs::read(night.join("night.json"))?),
        ))
    };
    let pinned = digest()?;
    let split = random()?;
    let mut grades = Vec::new();
    for round in ["trial", "confirmation"] {
        let seed = random()?;
        let play = |engine: &Path, side: &str| -> Result<Value, BoxError> {
            let out = options.out.join(round).join(side);
            let mut cmd = Command::new(engine);
            cmd.arg("fidelity")
                .arg("--nightly")
                .arg(night)
                .arg("--out")
                .arg(&out)
                .arg("--split")
                .arg(split.to_string())
                .arg("--seed")
                .arg(seed.to_string())
                .arg("--scenario")
                .arg(&options.scenario)
                .arg("--moments")
                .arg(options.moments.to_string())
                .arg("--nudges")
                .arg(options.nudges.to_string())
                .arg("--jobs")
                .arg(options.jobs.to_string())
                .arg("--whole-minutes")
                .arg(options.whole_minutes.to_string());
            if round == "confirmation" {
                cmd.arg("--holdout");
            }
            if let Some(dir) = &options.package_directory {
                cmd.arg("--package-directory").arg(dir);
            }
            if digest()? != pinned || !cmd.status()?.success() || digest()? != pinned {
                return Err("engine failed or inputs changed".into());
            }
            Ok(serde_json::from_slice(&fs::read(
                out.join("fidelity.json"),
            )?)?)
        };
        let reference = play(&base, "reference")?;
        let proposed = play(&candidate, "candidate")?;
        let gain = improvement(&reference, &proposed)?;
        println!("{round} reduction in mean gap: {gain:.6}");
        grades.push(serde_json::json!({"round":round,"draw":reference["draw"],"gain":gain,"seed":seed.to_string()}));
        let accepted = gain > 0.0 && round == "confirmation";
        let result = serde_json::json!({"accepted":accepted,"candidate":pinned.0.to_hex().to_string(),"reference":pinned.1.to_hex().to_string(),"split":split.to_string(),"rounds":grades});
        fs::write(
            options.out.join("verdict.json"),
            serde_json::to_vec_pretty(&result)?,
        )?;
        if gain <= 0.0 {
            return Err(format!("rejected on {round}").into());
        }
    }
    println!("Accepted on a fresh draw");
    Ok(())
}
