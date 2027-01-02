//! An unranked, paired contest for Captains. See docs/scale/captains.md.
mod controls;
mod deploy;
mod ground;
mod instructions;
mod report;
mod scene;
#[cfg(test)]
mod tests;
mod trial;

use crate::BoxError;
use aoe_server::civilisations::Civilisations;
use aoe_simulation::CaptainMind;
use controls::Idle;
use ground::Fields;
use serde::Serialize;
use std::{collections::BTreeSet, fs, path::Path, sync::Arc, time::Instant};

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
    /// Play nothing and count instructions on the land of the last run.
    #[arg(long)]
    cost: bool,
    #[arg(long, hide = true)]
    profile: bool,
}

/// A mind that competes, by name.
type Candidate = (&'static str, fn() -> Arc<dyn CaptainMind>);
/// Add a mind here. It meets today's and every other one in the same scenes.
const CANDIDATES: &[Candidate] = &[];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
enum Who {
    Today,
    Idle,
    Candidate(usize),
}

/// What moves a side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
enum Player {
    Mind(Who),
    /// A computer player's army without a Captain.
    Orders,
    Nobody,
}

impl Who {
    fn name(self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Idle => "Idle",
            Self::Candidate(i) => CANDIDATES.get(i).map_or("unlisted", |c| c.0),
        }
    }

    /// None keeps the mind every realm has.
    fn build(self) -> Option<Arc<dyn CaptainMind>> {
        match self {
            Self::Today => None,
            Self::Idle => Some(Arc::new(Idle)),
            Self::Candidate(i) => Some((CANDIDATES[i].1)()),
        }
    }
}

fn minds() -> Vec<Who> {
    let candidates = (0..CANDIDATES.len()).map(Who::Candidate);
    [Who::Today, Who::Idle]
        .into_iter()
        .chain(candidates)
        .collect()
}

pub(crate) fn run(options: Options) -> Result<(), BoxError> {
    let out = Path::new(OUT);
    fs::create_dir_all(out)?;
    let mut all = scene::all()?;
    let stored = out.join("fields.json");
    if options.cost || options.profile {
        // A run of some kinds drew only their land.
        let fields: Fields = serde_json::from_slice(&fs::read(&stored)?)?;
        all.retain(|scene| fields.contains_key(&scene.ground));
    }
    if options.cost {
        return report::write_cost(out, &instructions::measure(out, &all)?);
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
        return instructions::sample(&pool, source, &all, &fields, civilisations.as_ref(), out);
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
    eprintln!("land drawn at {:.1}s", began.elapsed().as_secs_f64());
    let minds = minds();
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
    contest.seconds = began.elapsed().as_secs_f64();
    report::write(out, &contest)
}
