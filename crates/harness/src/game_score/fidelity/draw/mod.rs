//! The private cache of one completed league game. Only the producer can
//! mark a set of moments as one night. A loose save stays private.
use super::{
    BoxError, Options, games,
    moments::{Game, Moment},
    scenarios::{Kind, SCENARIOS},
};
use crate::game_score::staging::place::{Mix, shuffled};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

mod pick;
#[cfg(test)]
mod tests;
mod verdict;

#[derive(Serialize, Deserialize)]
struct Night {
    run: u64,
    night: String,
    map: String,
    // Tick in the source game, not a local clock after a restart.
    files: BTreeMap<u64, (String, String)>,
}

pub(crate) fn keep_night(folder: &Path, run: u64, map: &str) -> Result<(), BoxError> {
    use std::io::BufRead;
    let stages = folder.parent().ok_or("missing stages")?;
    let first = std::io::BufReader::new(fs::File::open(stages.join("notes.jsonl"))?)
        .lines()
        .next()
        .ok_or("no night header")??;
    let header: serde_json::Value = serde_json::from_str(&first)?;
    let night = header["night"]
        .as_str()
        .ok_or("missing night date")?
        .to_owned();
    let mut files = BTreeMap::new();
    let mut dirs = fs::read_dir(folder)?.collect::<Result<Vec<_>, _>>()?;
    dirs.sort_by_key(|d| d.file_name());
    for dir in dirs {
        if !dir.file_type()?.is_dir() {
            continue;
        }
        let name = dir
            .file_name()
            .into_string()
            .map_err(|_| "invalid moment")?;
        let tick = name
            .split('-')
            .next()
            .ok_or("missing tick")?
            .parse::<u64>()?;
        for entry in fs::read_dir(dir.path())? {
            let path = entry?.path();
            if path.extension().is_some_and(|s| s == "save") {
                let hash = blake3::hash(&fs::read(&path)?).to_hex().to_string();
                let file = path
                    .strip_prefix(folder)?
                    .to_str()
                    .ok_or("invalid save name")?
                    .to_owned();
                files.entry(tick).or_insert((file, hash));
            }
        }
    }
    if files.len() < 2 {
        return Err("fewer than two league snapshots".into());
    }
    let manifest = Night {
        night,
        run,
        map: map.into(),
        files,
    };
    fs::write(folder.join("night.json"), serde_json::to_vec(&manifest)?)?;
    fs::rename(folder, stages.with_file_name("draws"))?;
    Ok(())
}

pub(super) struct Draw {
    pub night: String,
    pub run: u64,
    pub seed: u64,
    pub moments: Vec<Vec<Moment>>,
    pub whole: Vec<PathBuf>,
    pub ticks: Vec<u64>,
    ranked: Option<blake3::Hash>,
    pub copies: tempfile::TempDir,
}

/// Whole games skip the scene search that normally opens the terrain
/// store. A historical engine may need the atlas before it can load a save.
pub(super) fn prepare_map(dir: &Path, packages: &Path) -> Result<(), BoxError> {
    let night: Night = serde_json::from_slice(&fs::read(dir.join("night.json"))?)?;
    crate::game_score::stages::notes::moments::prepare_map(packages, &night.map)
}

/// The path of one snapshot of the night, its digest verified, in today's format.
fn checked(
    dir: &Path,
    file: &str,
    hash: &str,
    tick: u64,
    copies: &Path,
) -> Result<PathBuf, BoxError> {
    if !Path::new(file)
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)))
    {
        return Err("bad moment path".into());
    }
    let path = dir.join(file);
    let bytes = fs::read(&path)?;
    if blake3::hash(&bytes).to_hex().as_str() != hash {
        return Err("night snapshot changed".into());
    }
    #[cfg(any(test, feature = "save-upgrade"))]
    let path = crate::save_upgrade::league_copy(path, &bytes, copies.join(tick.to_string()))?;
    #[cfg(not(any(test, feature = "save-upgrade")))]
    let _ = (tick, copies);
    Ok(path)
}

/// Hands every snapshot of the night to `each`, one at a time: a large one takes gigabytes.
pub(super) fn each_snapshot(
    dir: &Path,
    mut each: impl FnMut(Game) -> Result<(), BoxError>,
) -> Result<(), BoxError> {
    let night: Night = serde_json::from_slice(&fs::read(dir.join("night.json"))?)?;
    let copies = tempfile::tempdir()?;
    for (tick, (file, hash)) in &night.files {
        let path = checked(dir, file, hash, *tick, copies.path())?;
        each(load(&path, *tick, &night.map)?)?;
    }
    Ok(())
}

pub(super) fn select(options: &Options, dir: &Path, packages: &Path) -> Result<Draw, BoxError> {
    let night: Night = serde_json::from_slice(&fs::read(dir.join("night.json"))?)?;
    let date = blake3::hash(night.night.as_bytes());
    let day = u64::from_le_bytes(date.as_bytes()[..8].try_into()?);
    let mut mix = Mix::new(night.run ^ day);
    let mut sources: Vec<_> = night.files.into_iter().collect();
    let seed = verdict::partition(options, &mut sources, night.run, &mut mix)?;
    let mut pool = pick::Pool::default();
    let mut paths = Vec::new();
    let copies = tempfile::tempdir()?;
    for (tick, (file, hash)) in sources {
        let path = checked(dir, &file, &hash, tick, copies.path())?;
        let game = load(&path, tick, &night.map)?;
        pool.add(&game, paths.len(), packages, options)?;
        paths.push((tick, path));
    }
    // Keep the game that supplied the cuts. It has already played on
    // from a stage list, so its orders are ready when it wins a draw.
    let mut ranked = None;
    let mut extra = None;
    if let Some(path) = &options.ranked {
        let game = games::ranked(path, packages, options.minutes, seed)?;
        println!("Adding {} to the draw", game.name);
        pool.add(&game, paths.len(), packages, options)?;
        ranked = Some(blake3::hash(&fs::read(path)?));
        extra = Some(game);
    }
    let indices = shuffled(paths.len() + usize::from(extra.is_some()), seed);
    let whole = indices
        .into_iter()
        .take(3.min(options.moments))
        .map(|i| match paths.get(i) {
            Some((_, path)) => path.clone(),
            None => options.ranked.clone().expect("ranked draw"),
        })
        .collect();
    let chosen = pool.choose(options.moments, seed);
    let mut moments: Vec<Vec<Moment>> = SCENARIOS.iter().map(|_| Vec::new()).collect();
    for (i, found) in chosen {
        let game = match paths.get(i) {
            Some((tick, path)) => load(path, *tick, &night.map)?,
            None => extra.take().ok_or("missing ranked draw")?,
        };
        for (scenario, place) in found {
            moments[scenario].push(game.cut(&place));
        }
    }
    let ticks = paths.iter().map(|(tick, _)| *tick).collect();
    Ok(Draw {
        night: night.night,
        run: night.run,
        seed,
        moments,
        whole,
        ticks,
        ranked,
        copies,
    })
}

fn load(path: &Path, tick: u64, map: &str) -> Result<Game, BoxError> {
    let mut game = games::save(path)?;
    if game.map != map {
        return Err("wrong league map".into());
    }
    if game.people != [aoe_core::PlayerId(0)] {
        return Err("wrong scripted seat".into());
    }
    // Folders use the league clock. The save writer converts every
    // snapshot to reference ticks, even on a ten-tick server.
    if u128::from(game.world.tick) * u128::from(aoe_server::Config::DEFAULT_SIM_HZ)
        != u128::from(tick) * u128::from(aoe_core::REFERENCE_HZ)
    {
        return Err(format!(
            "league tick {tick} differs from save tick {}",
            game.world.tick
        )
        .into());
    }
    // Seat zero is scripted by this league, there are no people in this game.
    game.people.clear();
    game.name = format!("nightly game at tick {tick}");
    game.minute = tick / games::MINUTE;
    game.late = game.minute >= 120;
    game.public = true;
    Ok(game)
}

pub(super) use verdict::challenge;

impl Draw {
    // Bind both engines to the same recipes, casts, places, source times
    // and whole starts. Only the opaque fingerprint enters the report.
    pub(super) fn fingerprint(&self) -> Result<String, BoxError> {
        let mut hash = blake3::Hasher::new();
        hash.update(&self.run.to_le_bytes());
        hash.update(&self.seed.to_le_bytes());
        hash.update(&serde_json::to_vec(&self.ticks)?);
        if let Some(ranked) = self.ranked {
            hash.update(ranked.as_bytes());
        }
        for (scenario, starts) in SCENARIOS.iter().zip(&self.moments) {
            hash.update(scenario.id.as_bytes());
            for m in starts {
                hash.update(format!("{} {} {:?} {:?}", m.map, m.game, m.place, m.cast).as_bytes());
            }
        }
        for path in &self.whole {
            hash.update(blake3::hash(&fs::read(path)?).as_bytes());
        }
        Ok(hash.finalize().to_hex().to_string())
    }
}
