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
        late: false,
        public: false,
    })
}

/// A stored stage list: what the computer players play on from.
pub(super) struct Stage {
    pub public: bool,
    pub name: String,
    /// Minutes the game had been played.
    pub minute: u64,
    pub start: SavedStart,
}

/// Ticks of a minute.
pub(super) const MINUTE: u64 = 60 * aoe_server::Config::DEFAULT_SIM_HZ as u64;

pub(super) fn list(path: &Path) -> Result<Stage, BoxError> {
    let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let stored: Stored = serde_json::from_slice(&bytes)?;
    // Frozen England AI run 46920042827. Only these exact bytes qualify without a producer mark.
    use sha2::Digest;
    const ENGLAND: [u8; 32] = [
        0x1e, 0xe6, 0xca, 0x73, 0xc1, 0x20, 0xb3, 0xb2, 0x1c, 0xc3, 0x49, 0x1e, 0xb9, 0xa0, 0x54,
        0xdd, 0x5b, 0x4a, 0xf9, 0x13, 0xc9, 0x8e, 0xb3, 0xe6, 0x33, 0x4c, 0x39, 0xe1, 0x3b, 0x92,
        0xfd, 0xd1,
    ];
    let public = stored.ai_game || <[u8; 32]>::from(sha2::Sha256::digest(&bytes)) == ENGLAND;
    Ok(Stage {
        public,
        name: if public {
            format!("nightly game on {}, {} stage", stored.place, stored.stage)
        } else {
            "private stage".to_owned()
        },
        minute: stored.tick / MINUTE,
        start: SavedStart {
            name: stored.stage,
            source_hash: blake3::hash(&bytes).to_hex().to_string(),
            map_hash: stored.package_hash,
            list: stored.list,
        },
    })
}

/// The threads a whole game is played on.
pub(super) fn runtime() -> std::io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
}

/// The game of a stored stage list, `minutes` later.
pub(super) fn stage(
    path: &Path,
    packages: &Path,
    minutes: u64,
    seed: u64,
) -> Result<Game, BoxError> {
    let Stage {
        public,
        name,
        minute,
        start,
    } = list(path)?;
    let world = runtime()?.block_on(async {
        let started = HeadlessMatch::start_saved(&start, None, packages, seed, &[], false).await?;
        for _ in 0..minutes * MINUTE {
            started.game.tick().await?;
        }
        started.game.snapshot().await
    })?;
    Ok(Game {
        name,
        // The clock starts again with a laid match.
        minute: minute + minutes,
        map: start.map_hash,
        people: Vec::new(),
        world,
        late: start.name == "late",
        public,
    })
}
