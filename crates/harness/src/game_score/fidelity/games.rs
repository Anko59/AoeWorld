//! The real games moments are cut from: a save, or a stage list of the nightly benchmark game that
//! the computer players play on for some minutes, so that everybody has orders again.
use super::super::{BoxError, stages::Stored};
use super::moments::Game;
use aoe_server::saved_start::{ReadSave, SavedStart};
use aoe_server::{HeadlessMatch, HeadlessPlan};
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
        cut: None,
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
    pub cut: Option<aoe_core::TileRect>,
}

/// Ticks of a minute.
pub(super) const MINUTE: u64 = 60 * aoe_server::Config::DEFAULT_SIM_HZ as u64;

pub(super) fn list(path: &Path) -> Result<Stage, BoxError> {
    read(path, false)
}

fn read(path: &Path, ranked: bool) -> Result<Stage, BoxError> {
    let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut stored: Stored = serde_json::from_slice(&bytes)?;
    aoe_server::civilisations::measurable(&mut stored.list)?;
    let public = stored.ai_game;
    if ranked
        && (!public
            || stored.cut.is_none()
            || !stored.place.starts_with("lend-")
            || !matches!(stored.tick, 6000 | 18000 | 30000)
            || stored.tick != stored.list.tick)
    {
        return Err("expected a public ranked arena".into());
    }
    Ok(Stage {
        public,
        cut: stored.cut,
        name: if public && stored.cut.is_some() {
            format!("ranked game {} at tick {}", stored.place, stored.tick)
        } else if public {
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

/// Every seated player uses the default AI. Placing the list can leave
/// a realm without units, so let the server seat the players it placed.
/// Explicit tournament candidates still require an exact slot match.
pub(super) async fn resume(
    start: &SavedStart,
    cut: Option<aoe_core::TileRect>,
    packages: &Path,
    seed: u64,
) -> Result<HeadlessMatch, aoe_server::HeadlessError> {
    let plan = HeadlessPlan {
        package_directory: packages.to_owned(),
        map_hash: start.map_hash.clone(),
        seats: HeadlessMatch::seat_players(&start.list).len(),
        seed,
        late_game_percent: None,
        record_orders: false,
        human: false,
        civilisations: None,
    };
    let (game, placed) = HeadlessMatch::from_stage_region(&plan, &start.list, cut, None).await?;
    if placed.units_skipped > 0 {
        let (_, seats) = game.seats_now().await;
        println!(
            "Stage placement skipped {} units, seated {} of {} realms",
            placed.units_skipped,
            seats.len(),
            plan.seats
        );
    }
    Ok(game)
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
    play(list(path)?, packages, minutes, seed)
}

pub(super) fn ranked(
    path: &Path,
    packages: &Path,
    minutes: u64,
    seed: u64,
) -> Result<Game, BoxError> {
    play(read(path, true)?, packages, minutes, seed)
}

fn play(stage: Stage, packages: &Path, minutes: u64, seed: u64) -> Result<Game, BoxError> {
    let world = runtime()?.block_on(async {
        let game = resume(&stage.start, stage.cut, packages, seed).await?;
        for _ in 0..minutes * MINUTE {
            game.tick().await?;
        }
        game.snapshot().await
    })?;
    Ok(Game {
        name: stage.name,
        // The clock starts again with a laid match.
        minute: stage.minute + minutes,
        map: stage.start.map_hash,
        cut: stage.cut,
        people: Vec::new(),
        world,
        late: stage.start.name == "late",
        public: stage.public,
    })
}
