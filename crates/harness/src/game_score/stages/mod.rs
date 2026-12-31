//! The nightly benchmark game (#1109, step 5): 99 AIs and the scripted person play on the place of
//! the day, and the game is kept at the ticks of `gates/benchmark/stages.json` as stage lists.
//!
//! A GitHub job lasts six hours at most, so the game runs as a chain of jobs. A job that reaches
//! its time budget writes a checkpoint, a stage list of where it stopped, and the next job lays the
//! job-created save for the league, or the bare list for a stage exercise. The AIs start again from what they own, exactly as a pull request does
//! when it plays from a stage. Stage lists are kept private, like the maps they lie on.
pub(crate) mod art;
mod catalogue;
mod league;
pub(crate) mod nightly;
pub(crate) mod notes;
pub(crate) mod reference;
pub(crate) mod save;
pub(crate) mod spread;
#[cfg(test)]
mod tests;

use super::pool::{Locations, Pool};
use aoe_server::{HeadlessMatch, HeadlessPlan};
use aoe_simulation::StageList;
use clap::Args;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Units alive that differ this much from one game to the next: another size of stage.
pub(crate) const RESIZED: f64 = 1.5;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(crate) const STAGES: &str = "gates/benchmark/stages.json";

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Stage {
    pub(crate) id: String,
    pub(crate) tick: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Stages {
    #[allow(dead_code)]
    doc: String,
    pub(crate) stages: Vec<Stage>,
    /// Ticks a pull request plays from a stage before it measures, then ticks it measures.
    pub(crate) settle: u64,
    pub(crate) measure: u64,
    pub(crate) seats: usize,
    /// Chained jobs at most, and the minutes each may play.
    pub(crate) jobs: u32,
    pub(crate) job_minutes: u64,
}

impl Stages {
    pub(crate) fn parse(text: &str) -> std::result::Result<Self, String> {
        let stages: Self = serde_json::from_str(text).map_err(|error| error.to_string())?;
        if stages.stages.is_empty()
            || stages
                .stages
                .windows(2)
                .any(|pair| pair[0].tick >= pair[1].tick)
        {
            return Err("stages: at least one, in growing tick order".to_owned());
        }
        Ok(stages)
    }

    pub(crate) fn read(root: &Path) -> Result<Self> {
        Ok(Self::parse(&fs::read_to_string(root.join(STAGES))?)?)
    }

    /// The tick to time the phases from, ahead of the stage at `stage`. After a restart at
    /// `restarted` the game settles first, as after any laid list: with no room left for that,
    /// how many ticks before the stage it restarted.
    fn timed_from(&self, stage: u64, restarted: Option<u64>) -> std::result::Result<u64, u64> {
        let from = stage.saturating_sub(self.measure);
        match restarted {
            Some(at) if at + self.settle > from => Err(stage.saturating_sub(at)),
            _ => Ok(from),
        }
    }
}

/// One stage list as stored: where and from which code it was played.
#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct Stored {
    /// Only a new AI match can establish this. Unknown provenance is private.
    #[serde(default)]
    pub(crate) ai_game: bool,
    pub(crate) place: String,
    pub(crate) package_hash: String,
    /// The public arena. Stage positions are relative to its top-left tile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) cut: Option<aoe_core::TileRect>,
    pub(crate) commit: String,
    /// The stage's id, or `checkpoint` for where a job stopped.
    pub(crate) stage: String,
    /// The game's tick (the list's own tick restarts with each laid match).
    pub(crate) tick: u64,
    pub(crate) list: StageList,
}

/// The place of the day: the good places of the pool in the order of the locations file, one a
/// day by the number of days since 1970.
pub(crate) fn place_of_the_day(locations: &Locations, pool: &Pool, day: u64) -> Option<String> {
    let good: Vec<&str> = locations
        .places
        .iter()
        .map(|place| place.id.as_str())
        .filter(|id| pool.places.iter().any(|p| p.id == *id && p.good))
        .collect();
    (!good.is_empty()).then(|| good[(day % good.len() as u64) as usize].to_owned())
}

#[derive(Args, Debug, Clone)]
pub(crate) struct Options {
    /// Public tournament kit revision pinned by the plan of this run.
    #[arg(long, requires = "run_id", conflicts_with = "from")]
    league: Option<String>,
    #[arg(long, requires = "league")]
    run_id: Option<u64>,
    /// Manual smoke game. Short lists, one forced handoff, no published stages or ranking.
    #[arg(long, requires = "league")]
    league_trial: bool,
    /// The place to play; omitted, the place of the day.
    #[arg(long)]
    place: Option<String>,
    /// The checkpoint to resume from (a stored list); omitted, a fresh start.
    #[arg(long)]
    from: Option<PathBuf>,
    /// Resume from `checkpoint.json` of the output directory when one is there: the legs of the
    /// nightly chain all run the same command.
    #[arg(long)]
    resume: bool,
    /// Minutes this job may play before it writes a checkpoint; omitted, the stages file's.
    #[arg(long)]
    budget_minutes: Option<u64>,
    /// The package directory; omitted, the shared home's.
    #[arg(long)]
    package_directory: Option<PathBuf>,
    #[arg(long, default_value = ".cache/benchmark/stages")]
    out: PathBuf,
    /// Save the game for its film (docs/scale/nightly-film.md): at its largest battles, and every
    /// so many ticks.
    #[arg(long)]
    moments: Option<u64>,
    /// The private civilisation catalogue the game is played with; omitted,
    /// local-assets/civilisations.json. A ranked night fails without it.
    #[arg(long)]
    civilisations: Option<PathBuf>,
    /// Delete the catalogue file once it is read, before any AI is built or started.
    #[arg(long)]
    remove_civilisations: bool,
}

fn days_since_1970() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() / 86_400)
}

fn write(out: &Path, name: &str, stored: &Stored) -> Result<()> {
    fs::create_dir_all(out)?;
    fs::write(
        out.join(format!("{name}.json")),
        serde_json::to_vec(stored)?,
    )?;
    eprintln!(
        "benchmark-stages: wrote {name} at tick {} ({} units)",
        stored.tick,
        stored.list.units.len()
    );
    Ok(())
}

pub(crate) fn run(options: Options) -> Result<()> {
    let root = std::env::current_dir()?;
    let mut stages = Stages::read(&root)?;
    if options.league_trial {
        for (i, stage) in stages.stages.iter_mut().enumerate() {
            stage.tick = (i as u64 + 1) * 600;
        }
    }
    let (locations, pool) = (Locations::read(&root)?, Pool::read(&root)?);
    let checkpoint = options.out.join("checkpoint.json");
    let from = options
        .from
        .clone()
        .or_else(|| (options.resume && checkpoint.is_file()).then_some(checkpoint));
    let resumed: Option<Stored> = match &from {
        Some(path) => Some(serde_json::from_slice(&fs::read(path)?)?),
        None => None,
    };
    if let Some(stored) = &resumed
        && stored.list.version != aoe_simulation::STAGE_VERSION
    {
        return Err(format!(
            "benchmark-stages: the checkpoint is a stage list of version {}, this code reads {}: play the game again from the start",
            stored.list.version,
            aoe_simulation::STAGE_VERSION
        )
        .into());
    }
    let place = match (&resumed, &options.place) {
        (Some(stored), _) => stored.place.clone(),
        (None, Some(place)) => place.clone(),
        (None, None) => place_of_the_day(&locations, &pool, days_since_1970())
            .ok_or("benchmark-stages: the pool has no good place")?,
    };
    let package_hash = pool
        .places
        .iter()
        .find(|pooled| pooled.id == place)
        .map(|pooled| pooled.package_hash.clone())
        .ok_or_else(|| format!("benchmark-stages: {place} is not in the pool"))?;
    // A checkpoint lies on the map it was played on: another map is another game.
    if let Some(stored) = resumed
        .as_ref()
        .filter(|stored| stored.package_hash != package_hash)
    {
        return Err(format!(
            "benchmark-stages: the checkpoint was played on map {}, the pool now has {package_hash} for {place}",
            stored.package_hash
        )
        .into());
    }
    let package_directory = options
        .package_directory
        .clone()
        .unwrap_or_else(super::pr::home::default_packages);
    let civilisations = catalogue::load(&options)?;
    let plan = HeadlessPlan {
        package_directory,
        map_hash: package_hash.clone(),
        seats: stages.seats,
        // Another deal of civilisations and starts every night, the same one on every leg of it.
        seed: options.run_id.unwrap_or(1),
        late_game_percent: None,
        record_orders: false,
        human: true,
        civilisations,
    };
    let budget = Duration::from_secs(60 * options.budget_minutes.unwrap_or(stages.job_minutes));
    let commit = super::revision();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let start = resumed.as_ref().map_or(0, |s| s.tick);
        let (game, mut sheet) = if let (Some(kit),Some(run)) = (&options.league, options.run_id) {
            let (game,sheet) = league::Sheet::start(&plan,resumed.as_ref(),&options.out,&place,&commit,kit,run).await?;
            (game,Some(sheet))
        } else { match &resumed {
            Some(stored) => {
                let (game, applied) = HeadlessMatch::from_stage(&plan, &stored.list).await?;
                // A unit sheltered in a building, or on ground that closed, goes to the nearest
                // free tile; one with none near is skipped.
                eprintln!(
                    "benchmark-stages: laid the checkpoint of tick {}: {} used trees and mines, {} buildings and {} units placed ({} moved to the nearest free tile), {} and {} skipped",
                    stored.tick,
                    applied.resources_placed,
                    applied.buildings_placed,
                    applied.units_placed,
                    applied.units_moved,
                    applied.buildings_skipped,
                    applied.units_skipped
                );
                (game, None)
            }
            None => (HeadlessMatch::start(&plan).await?, None),
            }
        };
        let about = notes::About {
            name: locations
                .places
                .iter()
                .find(|known| known.id == place)
                .map_or(place.as_str(), |known| known.name.as_str()),
            packages: &plan.package_directory,
            package_hash: &package_hash,
            // The league's paired comparisons need the same snapshots
            // even on nights when the original-art film is off.
            moments: options
                .moments
                .or_else(|| sheet.as_ref().map(|_| 36_000))
                .map(|every| (every, stages.stages.last().map_or(0, |stage| stage.tick))),
        };
        let mut notes = notes::Notes::open(&options.out, about, &game, resumed.is_some()).await?;
        let began = Instant::now();
        let last = stages.stages.last().map_or(0, |stage| stage.tick);
        let mut tick = start;
        let restarted = resumed.as_ref().map(|_| start);
        while tick < last {
            // The ticks before a stage are timed, as many as a pull request measures after it.
            let next = stages.stages.iter().find(|stage| stage.tick > tick);
            if next.is_some_and(|stage| stages.timed_from(stage.tick, restarted) == Ok(tick)) {
                let _ = (take_phases(&game), game.take_longest_parts());
            }
            game.tick().await?;
            let _ = game.take_delivered().await;
            tick += 1;
            notes.take(&game, tick).await?;
            let stage = stages.stages.iter().find(|stage| stage.tick == tick);
            if tick.is_multiple_of(600) && let Some(s) = &mut sheet {s.sample(&game).await;}
            let out_of_time = began.elapsed() >= budget || (options.league_trial && tick == 900);
            if stage.is_none() && !out_of_time {
                continue;
            }
            let list = game
                .gameplay()
                .inspect_scale_world(|world| world.stage_list())
                .await;
            let stored = |name: &str| Stored {
                cut: None,
                ai_game:resumed.as_ref().is_none_or(|checkpoint|checkpoint.ai_game),
                place: place.clone(),
                package_hash: package_hash.clone(),
                commit: commit.clone(),
                stage: name.to_owned(),
                tick,
                list: list.clone(),
            };
            if let Some(stage) = stage {
                match stages.timed_from(tick, restarted) {
                    Ok(from) => super::play::print_phases(&take_phases(&game), &game.take_longest_parts(), from, tick),
                    Err(ago) => eprintln!(
                        "phases before tick {tick}: not measured: restarted {ago} ticks before"
                    ),
                }
                game.gameplay()
                    .inspect_scale_world(|world| super::play::print_overlaps(world, tick))
                    .await;
                write(&options.out, &stage.id, &stored(&stage.id))?;
            }
            // Out of time on a stage tick too: the next job resumes from the checkpoint alone.
            if out_of_time && tick < last {
                write(&options.out, "checkpoint", &stored("checkpoint"))?;
                if let Some(s) = &mut sheet {s.end(&game,&options.out,began,start,true).await?;}
                notes.end(&options.out, began.elapsed())?;
                eprintln!(
                    "benchmark-stages: out of time at tick {tick} after {:.0} min; the next job resumes from checkpoint.json",
                    began.elapsed().as_secs_f64() / 60.0
                );
                return Ok(());
            }
        }
        if let Some(s) = &mut sheet {s.end(&game,&options.out,began,start,false).await?;}
        notes.end(&options.out, began.elapsed())?;
        let _ = fs::remove_file(options.out.join("checkpoint.json"));
        eprintln!("benchmark-stages: {place} reached tick {last}");
        Ok::<(), Box<dyn std::error::Error>>(())
    })
}

/// The time of each phase since the last call, microseconds: the game that never stopped, to set
/// beside the same phases once the stage is laid again.
fn take_phases(game: &HeadlessMatch) -> std::collections::BTreeMap<&'static str, u64> {
    let _ = game.take_viewer_micros();
    game.take_phase_totals()
}
