//! An unranked, paired contest for Captains. See docs/scale/captains.md.
mod controls;
mod deploy;
#[cfg(test)]
mod example;
mod ground;
mod instructions;
mod ledger;
mod minds;
mod report;
mod scene;
#[cfg(test)]
mod tests;
mod trial;

use crate::BoxError;
use aoe_server::civilisations::Civilisations;
use ground::Fields;
use minds::Who;
use serde::Serialize;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

const OUT: &str = ".cache/captains";
/// Draws of chance on each field.
const DRAWS: u64 = 3;

#[derive(clap::Parser)]
pub(crate) struct Options {
    /// Different cuts of land for each kind of ground.
    #[arg(long, default_value_t = 6, value_parser = clap::value_parser!(u32).range(1..=64))]
    starts: u32,
    /// Play only these kinds of scene.
    #[arg(long)]
    kind: Vec<String>,
    /// Play only today's mind and these.
    #[arg(long)]
    mind: Vec<String>,
    /// Play nothing and count instructions on the land of the last run.
    #[arg(long)]
    cost: bool,
    /// Play nothing and add the last run to this file, which the page reads.
    #[arg(long, requires_all = ["engine", "date"])]
    ledger: Option<PathBuf>,
    /// The revision of the game that played.
    #[arg(long)]
    engine: Option<String>,
    /// The day of the run, as 2027-01-31.
    #[arg(long)]
    date: Option<String>,
    #[arg(long, hide = true)]
    profile: bool,
}

/// What moves a side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
enum Player {
    Mind(Who),
    /// A computer player's army without a Captain.
    Orders,
    Nobody,
}

pub(crate) fn run(options: Options) -> Result<(), BoxError> {
    let out = Path::new(OUT);
    fs::create_dir_all(out)?;
    if let (Some(path), Some(engine), Some(date)) = (options.ledger, options.engine, options.date) {
        return ledger::add(&path, out, engine, date);
    }
    let minds = minds::chosen(&options.mind)?;
    let mut all = scene::all()?;
    let stored = out.join("fields.json");
    if options.cost || options.profile {
        // A run of some kinds drew only their land.
        let fields: Fields = serde_json::from_slice(&fs::read(&stored)?)?;
        all.retain(|scene| fields.contains_key(&scene.ground));
    }
    if options.cost {
        return report::write_cost(out, &instructions::measure(out, &all, &minds)?);
    }
    if let Some(unknown) = options
        .kind
        .iter()
        .find(|k| all.iter().all(|s| s.kind != **k))
    {
        return Err(format!("no scene is called {unknown}").into());
    }
    let chosen = |s: &scene::Scene| options.kind.is_empty() || options.kind.contains(&s.kind);
    let (stage, world) = ground::load()?;
    let source = ground::source(&world)?;
    let civilisations = Civilisations::installed()?;
    let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build()?;
    if options.profile {
        let fields: Fields = serde_json::from_slice(&fs::read(stored)?)?;
        return instructions::sample(
            &pool,
            source,
            &all,
            &fields,
            civilisations.as_ref(),
            &minds,
            out,
        );
    }
    let began = Instant::now();
    let grounds: BTreeSet<_> = all.iter().filter(|s| chosen(s)).map(|s| s.ground).collect();
    let fields = ground::draw(
        &stage,
        &world,
        civilisations.as_ref(),
        &grounds,
        options.starts as usize,
    )?;
    fs::write(stored, serde_json::to_vec(&fields)?)?;
    // A count of an earlier run does not belong to this one.
    let _ = fs::remove_file(out.join("cost.json"));
    eprintln!("land drawn at {:.1}s", began.elapsed().as_secs_f64());
    let mut rows = Vec::new();
    for (i, scene) in all.iter().enumerate().filter(|(_, s)| chosen(s)) {
        for (f, field) in fields[&scene.ground].iter().enumerate() {
            for job in (0..DRAWS).flat_map(|draw| trial::jobs(i, scene, f, draw, &minds)) {
                let row = pool.install(|| {
                    trial::run(source, field, scene, job, civilisations.as_ref(), false)
                        .map_err(|e| format!("{} {job:?}: {e}", scene.kind))
                })?;
                rows.push(row);
            }
        }
        eprintln!(
            "{} complete at {:.1}s",
            scene.kind,
            began.elapsed().as_secs_f64()
        );
    }
    fs::write(out.join("games.json"), serde_json::to_vec(&rows)?)?;
    let mut contest = report::contest(&all, &rows, &minds, civilisations.as_ref());
    contest.stage = format!("nightly game on {}, {} stage", stage.place, stage.stage);
    contest.night.clone_from(&stage.night);
    contest.seconds = began.elapsed().as_secs_f64();
    report::write(out, &contest)
}
