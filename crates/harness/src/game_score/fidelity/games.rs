//! The real games moments are cut from: a save, or a stage list of the nightly benchmark game that
//! the computer players play on for some minutes, so that everybody has orders again.
use super::super::{BoxError, stages::Stored};
use super::moments::Game;
use aoe_server::HeadlessMatch;
use aoe_server::saved_start::{ReadSave, SavedStart};
use std::{fs, path::Path};

fn name(path: &Path) -> String {
    let stem = path.file_stem().map(|stem| stem.to_string_lossy());
    stem.map_or_else(String::new, |stem| stem.into_owned())
}

/// The game of a person's save.
pub(super) fn save(path: &Path) -> Result<Game, BoxError> {
    let save = ReadSave::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(Game {
        // A save's file is named after the second it was written and what the person called it.
        name: name(path)
            .split_once('-')
            .map_or_else(|| name(path), |(_, called)| called.to_owned()),
        minute: save.world.tick / (60 * u64::from(aoe_core::REFERENCE_HZ)),
        map: save.map_hash,
        people: save.people,
        world: save.world,
        public: false,
    })
}

/// The game of a stored stage list, `minutes` later.
pub(super) fn stage(
    path: &Path,
    packages: &Path,
    minutes: u64,
    seed: u64,
) -> Result<Game, BoxError> {
    let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let stored: Stored = serde_json::from_slice(&bytes)?;
    let start = SavedStart {
        name: stored.stage.clone(),
        source_hash: blake3::hash(&bytes).to_hex().to_string(),
        map_hash: stored.package_hash.clone(),
        list: stored.list,
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let minute = 60 * u64::from(aoe_server::Config::DEFAULT_SIM_HZ);
    let world = runtime.block_on(async {
        let started = HeadlessMatch::start_saved(&start, None, packages, seed, &[], false).await?;
        for _ in 0..minutes * minute {
            started.game.tick().await?;
        }
        started.game.snapshot().await
    })?;
    Ok(Game {
        name: format!("nightly game on {}, {} stage", stored.place, stored.stage),
        // The clock starts again with a laid match.
        minute: stored.tick / minute + minutes,
        map: stored.package_hash,
        people: Vec::new(),
        world,
        public: true,
    })
}
