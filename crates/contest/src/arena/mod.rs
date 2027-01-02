//! An unranked, paired contest for Captains and Generals. See docs/scale/captains.md.
mod campaign;
mod controls;
mod deploy;
mod goals;
mod ground;
mod instructions;
mod ledger;
mod minds;
mod pictures;
mod report;
mod scene;
mod site;
#[cfg(test)]
mod tests;
mod town;
mod trial;

use crate::BoxError;
use crate::crash::named;
use aoe_server::civilisations::Civilisations;
use ground::Fields;
use minds::{League, Who};
use rayon::prelude::*;
use serde::Serialize;
use std::{collections::BTreeSet, fs, path::PathBuf, time::Instant};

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
    /// The Generals' scenes instead of the Captains'.
    #[arg(long)]
    generals: bool,
    /// The Captain who serves under every General, instead of today's.
    #[arg(long, requires = "generals")]
    captain: Option<String>,
    /// The Captains' results. Refuse the Captain unless this very file of his leads there.
    #[arg(long, requires = "captain")]
    leads_in: Option<PathBuf>,
    /// Fights at the same time. The results are the same with any number.
    #[arg(long, default_value_t = 4, value_parser = clap::value_parser!(u8).range(1..=64))]
    threads: u8,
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
    /// Play no contest and save three moments of each scene here, for its pictures on the page.
    #[arg(long)]
    pictures: Option<PathBuf>,
    /// The list of the pictures there are (`pictures.json`): leave out the scenes that are the same.
    #[arg(long, requires = "pictures")]
    pictured: Option<PathBuf>,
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
    if let Some(out) = &options.pictures {
        return pictures::save(out, options.pictured.as_deref(), &options.kind);
    }
    let league = if options.generals {
        League::Generals
    } else {
        League::Captains
    };
    let out = league.out();
    fs::create_dir_all(out)?;
    if let (Some(path), Some(engine), Some(date)) = (options.ledger, options.engine, options.date) {
        return ledger::add(&path, league, engine, date);
    }
    let minds = minds::chosen(league, &options.mind)?;
    let mut all = scene::all(league)?;
    let mut flags = Vec::new();
    if league == League::Generals {
        flags.push("--generals");
    }
    if let Some(name) = &options.captain {
        let found = minds::chosen(League::Captains, std::slice::from_ref(name))?;
        let captain = found.last().copied().unwrap_or_default();
        if let Some(path) = &options.leads_in {
            let results: ledger::Ledger = serde_json::from_slice(&fs::read(path)?)?;
            let [_, source] = captain.about(League::Captains);
            if !results.leads(name, source) {
                return Err(format!(
                    "{name} does not lead with the file he has now: play the Captains again first"
                )
                .into());
            }
        }
        all.iter_mut().for_each(|scene| scene.captain = captain);
        flags.extend(["--captain", name]);
    }
    let stored = out.join("fields.json");
    if options.cost || options.profile {
        // A run of some kinds drew only their land.
        let fields: Fields = serde_json::from_slice(&fs::read(&stored)?)?;
        all.retain(|scene| fields.contains_key(&scene.ground));
    }
    if options.cost {
        return report::write_cost(out, &instructions::measure(out, &all, &minds, &flags)?);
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
    let players = rayon::ThreadPoolBuilder::new()
        .num_threads(options.threads.into())
        .build()?;
    let began = Instant::now();
    let grounds: BTreeSet<_> = all.iter().filter(|s| chosen(s)).map(|s| s.ground).collect();
    let fields = ground::draw(
        &stage,
        &world,
        civilisations.as_ref(),
        &grounds,
        options.starts as usize,
        |cut, ground, field, index| {
            players.install(|| {
                let known = civilisations.as_ref();
                site::holds(source, cut, &all, ground, field, index, known)
            })
        },
    )?;
    fs::write(stored, serde_json::to_vec(&fields)?)?;
    // A count of an earlier run does not belong to this one.
    let _ = fs::remove_file(out.join("cost.json"));
    eprintln!("land drawn at {:.1}s", began.elapsed().as_secs_f64());
    let mut rows = Vec::new();
    for (i, scene) in all.iter().enumerate().filter(|(_, s)| chosen(s)) {
        let fields = &fields[&scene.ground];
        let jobs: Vec<_> = (0..fields.len())
            .flat_map(|f| (0..league.draws()).map(move |draw| (f, draw)))
            .flat_map(|(f, draw)| trial::jobs(i, scene, f, draw, &minds))
            .collect();
        // Each fight keeps to one worker of its own.
        let alone = || rayon::ThreadPoolBuilder::new().num_threads(1).build();
        let played: Result<Vec<_>, BoxError> = players.install(|| {
            let fights = jobs.into_par_iter().map_init(alone, |own, job| {
                let own = own.as_ref().map_err(|e| e.to_string())?;
                own.install(|| {
                    let field = &fields[job.field];
                    let known = civilisations.as_ref();
                    let game = || trial::run(source, field, scene, job, known, false);
                    Ok(named(|| format!("{} {job:?}", scene.kind), game)?)
                })
            });
            fights.collect()
        });
        rows.extend(played?);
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
