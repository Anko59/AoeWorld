//! A match played without HTTP, a socket or a clock: the way in for the game
//! score (`aoe-harness game-score`, docs/scale/game-score.md).
//!
//! It does what `POST /match` does for a known map package, through the same
//! `launch` and `install`, and leaves the loop to the caller: every call of
//! `HeadlessMatch::tick` is one `GameplayService::tick`, whenever the caller
//! wants it. Every slot is an AI seat played by the Rust AI in process.
use super::{MatchRules, StartUnits, install, launch, saves};
use crate::{AiRuntime, AppState, Config, GameplayService};
use aoe_map::{EnvironmentPageProvider, MapPackage};
use aoe_simulation::GameWorld;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
};

/// How a headless match starts.
#[derive(Clone, Debug)]
pub struct HeadlessPlan {
    /// The directory that holds the map package (`<hash>.json` and its pages).
    pub package_directory: PathBuf,
    /// The package to play on, by its content hash (64 hex digits).
    pub map_hash: String,
    /// Seats, all played by the Rust AI.
    pub seats: usize,
    /// Seeds the village layout, as `seed` of `POST /match`.
    pub seed: u64,
    /// The late-game recipe (`late_game.rs`) at this scale in percent (0 and
    /// 100 keep the owner's shapes), seeded around every village before the
    /// first tick. `None` is a fresh start.
    pub late_game_percent: Option<u32>,
    /// Keep the orders the seats had applied (`HeadlessMatch::order_log`). It
    /// costs one serialization per order on the tick path: off, a run is timed
    /// as a live server runs.
    pub record_orders: bool,
}

/// What `HeadlessMatch::save` wrote. Its type is not exported: a caller reads the fields.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SavedState {
    pub id: String,
    /// The tick the game was saved at, counted in reference ticks (ten a game second).
    pub tick: u64,
    pub units: usize,
    pub buildings: usize,
    pub seats: usize,
    /// Size of the `.save` file.
    pub bytes: u64,
    /// The map package the save is bound to.
    pub map_hash: String,
}

#[derive(Debug, thiserror::Error)]
#[error("headless match: {0}")]
pub struct HeadlessError(String);

/// A running match with nobody connected.
pub struct HeadlessMatch {
    /// Held for the seats, which fetch their map chunks through it.
    _state: AppState,
    gameplay: GameplayService,
}

/// The state of a server that serves `directory`, and the package `hash` in it.
async fn open(directory: &Path, hash: &str) -> Result<(AppState, MapPackage), HeadlessError> {
    let config = Config {
        bind: ([127, 0, 0, 1], 0).into(),
        scenario: aoe_scenario::SMOKE,
        tick_hz: Config::DEFAULT_SIM_HZ,
        asset_pack: None,
        map_package_directory: Some(directory.to_owned()),
        open_map_package: None,
        map_worker: None,
        geodata_cache_directory: Config::DEFAULT_GEODATA_CACHE_DIRECTORY.into(),
    };
    let state =
        AppState::new(&config, "headless").map_err(|error| HeadlessError(error.to_string()))?;
    let package = state
        .map_packages
        .read()
        .await
        .get(hash)
        .cloned()
        .ok_or_else(|| HeadlessError(format!("no map package {hash}")))?;
    Ok((state, package))
}

impl HeadlessMatch {
    /// The world of a package exactly as a match loads it (its page residency, its prepared
    /// navigation, the simulation's clock rate), with no village, no unit, no seat and no AI.
    /// For a scenario that stages its own units and ticks the world itself with
    /// `GameWorld::advance`, which is what one `GameplayService::tick` does for a world
    /// nobody sends orders to (the game score's `march` and `battle`).
    pub async fn bare_world(directory: &Path, map_hash: &str) -> Result<GameWorld, HeadlessError> {
        let (state, package) = open(directory, map_hash).await?;
        let cancelled = Arc::new(AtomicBool::new(false));
        let provider = crate::maps::page_residency(&state, &package, cancelled)
            .await
            .map_err(|(_, message)| HeadlessError(message))?;
        let (hash, directory) = (package.content_hash, directory.to_owned());
        tokio::task::spawn_blocking(move || {
            let mut world = match provider {
                Some(provider) => GameWorld::from_page_provider(
                    package,
                    provider as Arc<dyn EnvironmentPageProvider>,
                ),
                None => GameWorld::from_map(package),
            }
            .map_err(|error| HeadlessError(error.to_string()))?;
            world.set_tick_hz(Config::sim_hz_from_env());
            crate::map_store::navigation::prepare_world(&world, hash, Some(&directory), &|| false)
                .map_err(HeadlessError)?;
            world
                .prepare_navigation(&|| false)
                .map_err(|error| HeadlessError(error.to_string()))?;
            Ok(world)
        })
        .await
        .map_err(|_| HeadlessError("the world task failed".to_owned()))?
    }

    /// Loads the package directory, builds the match and seats its AIs.
    pub async fn start(plan: &HeadlessPlan) -> Result<Self, HeadlessError> {
        let (state, package) = open(&plan.package_directory, &plan.map_hash).await?;
        let rules = match plan.late_game_percent {
            None => MatchRules::default(),
            Some(percent) => MatchRules::new(Some(StartUnits {
                late_game: true,
                late_game_scale: percent,
                ..StartUnits::default()
            }))
            .map_err(|error| HeadlessError(error.to_string()))?,
        }
        .with_seed(plan.seed);
        let launched = launch(&state, package, vec![false; plan.seats], rules)
            .await
            .map_err(|(_, message)| HeadlessError(message))?;
        launched.service.ai_seats.record_orders(plan.record_orders);
        let gameplay = launched.service.clone();
        install(&state, launched.service, AiRuntime::Rust).await;
        Ok(Self {
            _state: state,
            gameplay,
        })
    }

    /// Resumes a save the way the game's main menu does (the same restore, the same warm-up) and
    /// seats every slot with the Rust AI again: the AI brains start with no memory of their own
    /// and read the world through their view, as after a resume in the game.
    ///
    /// `packages` holds the map package the save was made on, `saves` holds `<id>.save` and its
    /// card `<id>.json`; `record_orders` is as in `HeadlessPlan`.
    pub async fn resume(
        packages: &Path,
        saves: &Path,
        id: &str,
        record_orders: bool,
    ) -> Result<Self, HeadlessError> {
        let loaded = saves::read_save(saves, id).map_err(|(_, message)| HeadlessError(message))?;
        let (state, package) = open(packages, &loaded.card.map_hash).await?;
        let (_guard, cancelled) = crate::maps::request_cancellation();
        let provider = crate::maps::page_residency(&state, &package, cancelled.clone())
            .await
            .map_err(|(_, message)| HeadlessError(message))?;
        let directory = state.map_package_directory.clone();
        let (service, _report) = tokio::task::spawn_blocking(move || {
            saves::resume_service(
                package,
                provider.map(|value| value as Arc<dyn EnvironmentPageProvider>),
                &loaded,
                &|| cancelled.load(std::sync::atomic::Ordering::Acquire),
                directory.as_deref(),
                Config::sim_hz_from_env(),
            )
        })
        .await
        .map_err(|_| HeadlessError("the resume task failed".to_owned()))?
        .map_err(|error| HeadlessError(error.to_string()))?;
        service.ai_seats.record_orders(record_orders);
        let gameplay = service.clone();
        install(&state, service, AiRuntime::Rust).await;
        Ok(Self {
            _state: state,
            gameplay,
        })
    }

    /// Writes the match as it stands to `directory` with the game's own save format (`saves.rs`),
    /// under a name that starts with `name`.
    pub async fn save(&self, directory: &Path, name: &str) -> Result<SavedState, HeadlessError> {
        let card = self
            .gameplay
            .save_game(directory.to_owned(), name.to_owned())
            .await
            .map_err(HeadlessError)?;
        Ok(SavedState {
            id: card.id,
            tick: card.tick,
            units: card.units,
            buildings: card.buildings,
            seats: card.opponents,
            bytes: card.bytes,
            map_hash: card.map_hash,
        })
    }

    /// One tick, as the server's clock would call it.
    pub async fn tick(&self) {
        self.gameplay.tick().await;
    }

    /// The match, to read through `inspect_scale_world`.
    pub fn gameplay(&self) -> &GameplayService {
        &self.gameplay
    }

    /// One line per order the seats had applied, in application order: tick,
    /// player, sequence, result and the order itself. Empty unless the plan
    /// asked for the orders to be recorded.
    pub fn order_log(&self) -> Vec<String> {
        self.gameplay
            .ai_order_log()
            .into_iter()
            .map(|order| {
                format!(
                    "{} {} {} {:?} {}",
                    order.tick, order.player.0, order.sequence, order.result, order.order
                )
            })
            .collect()
    }
}
