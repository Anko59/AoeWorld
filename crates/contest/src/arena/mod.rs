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

use crate::{
    BoxError,
    crash::named,
    watch::{self, PATIENCE},
    workers::{self, Workers},
};
use aoe_server::civilisations::Civilisations;
use ground::{Field, Fields};
use minds::League;
pub(crate) use minds::Who;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fs, path::PathBuf, process::Command, time::Instant};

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
    /// Play what the run that started this process asks for.
    #[arg(long, hide = true)]
    play: bool,
}

/// What moves a side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Player {
    Mind(Who),
    /// A computer player's army without a Captain.
    Orders,
    Nobody,
}

/// All that a process needs to play one game.
#[derive(Clone, Serialize, Deserialize)]
struct Game {
    /// For messages.
    kind: String,
    job: trial::Job,
    field: Field,
    /// Who serves under a General.
    captain: Who,
}

impl workers::Game for Game {
    fn minds(&self) -> BTreeSet<Who> {
        let mut minds = BTreeSet::from([self.captain]);
        minds.extend(self.job.minds.iter().filter_map(|player| match player {
            Player::Mind(who) => Some(*who),
            _ => None,
        }));
        minds.retain(|who| who.entered());
        minds
    }

    fn name(&self) -> String {
        let sides = self.job.minds.map(|player| match player {
            Player::Mind(who) => who.name(),
            Player::Orders => "a computer's army",
            Player::Nobody => "nobody",
        });
        let [one, other] = sides;
        let (field, seed) = (self.job.field, self.job.seed);
        format!(
            "{}, land {field}, seed {seed}, {one} against {other}",
            self.kind
        )
    }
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
    let mut minds = minds::chosen(league, &options.mind)?;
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
    if options.play {
        let (_, world) = ground::load()?;
        let source = ground::source(&world)?;
        let civilisations = Civilisations::installed()?;
        let known = civilisations.as_ref();
        // Each fight keeps to one worker of its own.
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build()?;
        return watch::serve(PATIENCE, |game: Game| {
            let scene = &all[game.job.scene];
            let play = || trial::run(source, &game.field, scene, game.job, known, false);
            pool.install(|| named(|| workers::Game::name(&game), play))
        });
    }
    let stored = out.join("fields.json");
    let marked = out.join("stopped.json");
    if options.cost || options.profile {
        // A run of some kinds drew only their land.
        let fields: Fields = serde_json::from_slice(&fs::read(&stored)?)?;
        all.retain(|scene| fields.contains_key(&scene.ground));
    }
    if options.cost {
        // Who ended a process would do so again, and nothing would stop it here.
        let stopped: Vec<Who> = match fs::read(&marked) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(_) => return Err("the last run did not end: play it again before counting".into()),
        };
        minds.retain(|who| !stopped.contains(who));
        if all.iter().any(|scene| stopped.contains(&scene.captain)) {
            return Err("the Captain who serves was stopped: nothing to count".into());
        }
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
    // This process makes no entered mind, which could keep it for ever. Who serves changes no
    // place on the land.
    let mut served = all.clone();
    served
        .iter_mut()
        .for_each(|scene| scene.captain = Who::Today);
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
                site::holds(source, cut, &served, ground, field, index, known)
            })
        },
    )?;
    fs::write(stored, serde_json::to_vec(&fields)?)?;
    // What an earlier run counted, and whom it stopped, does not belong to this one.
    let _ = fs::remove_file(out.join("cost.json"));
    let _ = fs::remove_file(&marked);
    eprintln!("land drawn at {:.1}s", began.elapsed().as_secs_f64());
    let command = || {
        let mut command = Command::new(std::env::current_exe()?);
        command.arg("--play").args(&flags);
        Ok(command)
    };
    let mut workers = Workers::new(options.threads.into(), command);
    let mut stopped = Vec::new();
    let mut rows = Vec::new();
    for (i, scene) in all.iter().enumerate().filter(|(_, s)| chosen(s)) {
        let fields = &fields[&scene.ground];
        let games: Vec<_> = (0..fields.len())
            .flat_map(|f| (0..league.draws()).map(move |draw| (f, draw)))
            .flat_map(|(f, draw)| trial::jobs(i, scene, f, draw, &minds))
            .map(|job| Game {
                kind: scene.kind.clone(),
                job,
                field: fields[job.field].clone(),
                captain: scene.captain,
            })
            .collect();
        let before = workers.out().clone();
        rows.extend(workers.kind::<_, trial::Row>(&games)?);
        for who in workers.out().difference(&before) {
            stopped.push((*who, scene.title.clone()));
        }
        eprintln!(
            "{} complete at {:.1}s",
            scene.kind,
            began.elapsed().as_secs_f64()
        );
    }
    let all_stopped: Vec<_> = stopped.iter().map(|(who, _)| who).collect();
    fs::write(marked, serde_json::to_vec(&all_stopped)?)?;
    fs::write(out.join("games.json"), serde_json::to_vec(&rows)?)?;
    let mut contest = report::contest(&all, &rows, &minds, civilisations.as_ref());
    // The Captain who serves is in no table, and a General may have his name.
    stopped.retain(|(who, _)| minds.contains(who));
    contest.stop(&stopped);
    contest.stage = format!("nightly game on {}, {} stage", stage.place, stage.stage);
    contest.night.clone_from(&stage.night);
    contest.seconds = began.elapsed().as_secs_f64();
    report::write(out, &contest)
}
