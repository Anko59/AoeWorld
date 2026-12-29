//! `unseen-grade`: the distance of a model's predictions, or of the recorded unwatched plays, from
//! the watched plays of recorded fights, and what each costs.
use super::super::super::BoxError;
use super::outcome::{Outcome, Play};
use super::score::{METRICS, Strength, averaged, chance, errors};
use clap::Args;
use nix::sys::resource::{UsageWho, getrusage};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Args, Debug)]
pub struct Options {
    /// Recorded fights, one folder each.
    #[arg(long)]
    fights: PathBuf,
    /// Predictions to grade, `<fight>.json` each. A model command writes them here.
    #[arg(long)]
    predictions: Option<PathBuf>,
    /// A model: run once with a folder of starts and a folder for its predictions.
    #[arg(last = true)]
    model: Vec<String>,
}

struct Fight {
    id: String,
    kind: String,
    folder: PathBuf,
    start: Strength,
    watched: Vec<Play>,
    unwatched: Vec<Play>,
}

#[derive(serde::Deserialize)]
struct Start {
    kind: String,
    men: [usize; 2],
    buildings: usize,
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, BoxError> {
    let bytes = fs::read(path).map_err(|why| format!("{}: {why}", path.display()))?;
    Ok(serde_json::from_slice(&bytes).map_err(|why| format!("{}: {why}", path.display()))?)
}

fn plays(folder: &Path, mode: &str) -> Result<Vec<Play>, BoxError> {
    (0..)
        .map(|n| folder.join(format!("{mode}-{n}.json")))
        .take_while(|path| path.exists())
        .map(|path| read(&path))
        .collect()
}

fn fights(folder: &Path) -> Result<Vec<Fight>, BoxError> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        let folder = entry?.path();
        if !folder.join("start.json").exists() {
            continue;
        }
        let start: Start = read(&folder.join("start.json"))?;
        let id = folder.file_name().and_then(|name| name.to_str());
        let fight = Fight {
            id: id.ok_or("fight folder name")?.to_owned(),
            kind: start.kind,
            start: Strength {
                men: start.men,
                buildings: start.buildings,
            },
            watched: plays(&folder, "watched")?,
            unwatched: plays(&folder, "unwatched")?,
            folder,
        };
        if fight.watched.len() < 2 || fight.unwatched.is_empty() {
            return Err(format!("{}: too few plays", fight.id).into());
        }
        found.push(fight);
    }
    if found.is_empty() {
        return Err("no recorded fights here".into());
    }
    found.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(found)
}

fn children_seconds() -> Result<f64, BoxError> {
    let used = getrusage(UsageWho::RUSAGE_CHILDREN)?;
    let (user, system) = (used.user_time(), used.system_time());
    let whole = user.tv_sec() + system.tv_sec();
    let micro = user.tv_usec() + system.tv_usec();
    Ok(whole as f64 + micro as f64 / 1e6)
}

/// Runs the model on the starts alone, and gives back its processor seconds.
fn run_model(model: &[String], fights: &[Fight], into: &Path) -> Result<f64, BoxError> {
    let starts = tempfile::tempdir()?;
    for fight in fights {
        let to = starts.path().join(format!("{}.json", fight.id));
        fs::copy(fight.folder.join("start.json"), to)?;
    }
    fs::create_dir_all(into)?;
    let before = children_seconds()?;
    let ended = Command::new(&model[0])
        .args(&model[1..])
        .arg(starts.path())
        .arg(into)
        .status()?;
    if !ended.success() {
        return Err(format!("the model ended with {ended}").into());
    }
    Ok(children_seconds()? - before)
}

/// An error beside chance, both at least one percent or one second: where all full plays agree,
/// a wrong prediction still counts.
pub(super) fn times_chance(mine: f64, chance: f64) -> f64 {
    mine.max(1.0) / chance.max(1.0)
}

fn line(name: &str, unit: &str, mine: Option<f64>, chance: Option<f64>) -> Option<f64> {
    let (mine, chance) = (mine?, chance?);
    let times = times_chance(mine, chance);
    println!("| {name} | {mine:.1} {unit} | {chance:.1} | {times:.2} |");
    Some(times)
}

pub fn run(options: Options) -> Result<(), BoxError> {
    let fights = fights(&options.fights)?;
    let kept = tempfile::tempdir()?;
    let predictions = match (&options.predictions, options.model.is_empty()) {
        (Some(folder), _) => Some(folder.clone()),
        (None, false) => Some(kept.path().to_owned()),
        (None, true) => None,
    };
    let model_seconds = match &predictions {
        Some(folder) if !options.model.is_empty() => {
            Some(run_model(&options.model, &fights, folder)?)
        }
        _ => None,
    };
    let mut all = Vec::new();
    for fight in &fights {
        let truth: Vec<&Outcome> = fight.watched.iter().map(|p| &p.outcome).collect();
        let mine = match &predictions {
            Some(folder) => {
                let guess: Outcome = read(&folder.join(format!("{}.json", fight.id)))?;
                errors(&guess, &truth, fight.start)
            }
            None => {
                let each = fight.unwatched.iter();
                let each = each.map(|p| errors(&p.outcome, &truth, fight.start));
                averaged(&each.collect::<Vec<_>>())
            }
        };
        all.push((fight, mine, chance(&truth, fight.start)));
    }
    let graded = if predictions.is_some() {
        "the predictions"
    } else {
        "the recorded unwatched plays"
    };
    for kind in ["battle", "assault"] {
        let of: Vec<_> = all.iter().filter(|(f, ..)| f.kind == kind).collect();
        if of.is_empty() {
            continue;
        }
        println!("\n## {kind}: {} fights, {graded}\n", of.len());
        println!("| Compared | Error | Chance | Times chance |\n|---|---|---|---|");
        let mine = averaged(&of.iter().map(|f| f.1).collect::<Vec<_>>());
        let by_chance = averaged(&of.iter().map(|f| f.2).collect::<Vec<_>>());
        let times: Vec<f64> = METRICS
            .iter()
            .enumerate()
            .filter_map(|(n, (name, unit))| line(name, unit, mine[n], by_chance[n]))
            .collect();
        let grade = times.iter().sum::<f64>() / times.len().max(1) as f64;
        println!("\nGrade ({kind}): {grade:.2} times chance (1 is as near as a full play)");
    }
    println!("\n## Each fight: losses error / chance, % of a side\n");
    for (fight, mine, by_chance) in &all {
        let shown = |v: Option<f64>| v.map_or_else(|| "-".to_owned(), |v| format!("{v:.1}"));
        println!("{}: {} / {}", fight.id, shown(mine[0]), shown(by_chance[0]));
    }
    cost(&fights, model_seconds);
    Ok(())
}

fn cost(fights: &[Fight], model_seconds: Option<f64>) {
    let seconds = |of: fn(&Fight) -> &Vec<Play>| {
        let each = fights.iter().map(|fight| {
            let plays = of(fight);
            plays.iter().map(|p| p.cpu_ns as f64 / 1e9).sum::<f64>() / plays.len() as f64
        });
        each.sum::<f64>()
    };
    let today = seconds(|f| &f.unwatched);
    let full = seconds(|f| &f.watched);
    println!("\nCost of the recorded fights once, in processor seconds of the recording machine:");
    println!("full play {full:.2}, today's unwatched play {today:.2}");
    if let Some(model) = model_seconds {
        println!(
            "model {model:.2} s on this machine = {:.3} times today's (machines differ)",
            model / today.max(1e-9)
        );
    }
}
