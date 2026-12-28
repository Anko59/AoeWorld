//! A match played without HTTP, a socket or a clock: the way in for the game
//! score (`aoe-harness game-score`, docs/scale/game-score.md).
//!
//! It uses the same match launcher as `POST /match` for a known map package
//! and leaves the loop to the caller: every call of
//! `HeadlessMatch::tick` is one `GameplayService::tick`, whenever the caller
//! wants it. Every slot is an AI seat played by the Rust AI in process, except
//! slot 0 when the plan asks for a person (`human`). This driver schedules
//! those seats explicitly so game-score histories can be compared.
mod challenge;
mod events;
mod game_result;
mod human;
mod picture;
mod save_every;
mod saved;
mod snapshot;
pub(super) mod stage;
#[cfg(test)]
mod tests;

use super::{MatchRules, StartUnits, ai_seats::SteppedSeats, launch};
use crate::{AppState, Config, GameplayService};
use aoe_map::{EnvironmentPageProvider, MapPackage};
use aoe_simulation::GameWorld;
pub use challenge::{Challenge, choose as choose_challenge, cut_list};
pub use human::Delivered;
pub use saved::{SavedStart, StartRecord, Started};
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
    /// Slot 0 is a scripted person instead of an AI: it watches like a browser
    /// and gives a few orders, by tick number (`human.rs`).
    pub human: bool,
}

/// The server's work for its viewers since the last call, in microseconds: the
/// tick phases of the fan-out (`gameplay/tick.rs`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ViewerMicros {
    pub fanout_wait: u64,
    pub viewers: u64,
    pub frame: u64,
    pub session_views: u64,
    pub delivery: u64,
}

#[derive(Debug, thiserror::Error)]
#[error("headless match: {0}")]
pub struct HeadlessError(String);

/// A running match with nobody connected.
pub struct HeadlessMatch {
    seats: tokio::sync::Mutex<SteppedSeats>,
    /// Kills and losses earned before the last reload, in seat order.
    saved_combat: Vec<[u64; 2]>,
    gameplay: GameplayService,
    human: Option<tokio::sync::Mutex<human::Human>>,
    /// Everything that happens, written down for the league's authors (`events.rs`).
    events: tokio::sync::Mutex<Option<events::EventLog>>,
    /// Saves and notes taken while it plays (`save_every.rs`).
    kept: tokio::sync::Mutex<save_every::Kept>,
    /// Every tick phase drained so far, microseconds, plus `ai_seats`: the
    /// stepped seats' decisions before each tick (`take_phase_totals`).
    phase_totals: std::sync::Mutex<std::collections::BTreeMap<&'static str, u64>>,
}

/// The state of a server that serves `directory`, and the package `hash` in it.
async fn open(directory: &Path, hash: &str) -> Result<(AppState, MapPackage), HeadlessError> {
    open_source(directory, hash, true).await
}

async fn open_source(
    directory: &Path,
    hash: &str,
    bake: bool,
) -> Result<(AppState, MapPackage), HeadlessError> {
    let config = Config {
        bind: ([127, 0, 0, 1], 0).into(),
        scenario: aoe_scenario::SMOKE,
        tick_hz: Config::DEFAULT_SIM_HZ,
        asset_pack: None,
        map_package_directory: bake.then(|| directory.to_owned()),
        open_map_package: None,
        map_worker: None,
        geodata_cache_directory: Config::DEFAULT_GEODATA_CACHE_DIRECTORY.into(),
    };
    if bake {
        super::history::settle(directory);
    }
    let mut state =
        AppState::new(&config, "headless").map_err(|error| HeadlessError(error.to_string()))?;
    if !bake {
        // Directory loading repairs missing atlases for every package. A cut
        // only reads its selected source and never writes to the store.
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(HeadlessError("invalid source hash".into()));
        }
        let package = crate::read_package(&directory.join(format!("{hash}.json")))
            .map_err(|error| HeadlessError(error.to_string()))?;
        if package.content_hash_hex() != hash {
            return Err(HeadlessError("source hash mismatch".into()));
        }
        crate::map_store::verify_environment(directory, &package)
            .map_err(|error| HeadlessError(error.to_string()))?;
        state.map_package_directory = Some(directory.to_owned());
        state
            .map_packages
            .write()
            .await
            .insert(hash.into(), package.clone());
        return Ok((state, package));
    }
    let package = state
        .map_packages
        .read()
        .await
        .get(hash)
        .cloned()
        .ok_or_else(|| HeadlessError(format!("no map package {hash}")))?;

    // A headless match is measured: bake the package's static navigation and
    // water before the first tick (once; later opens map the file), instead
    // of ticking on lazy terrain beside a background bake.
    let (prepared, directory) = (package.clone(), directory.to_owned());
    tokio::task::spawn_blocking(move || {
        crate::map_store::navigation::prepare_package(
            &prepared,
            Some(&directory),
            &|| false,
            &|_, _| {},
        )
    })
    .await
    .map_err(|_| HeadlessError("the navigation task failed".to_owned()))?
    .map_err(HeadlessError)?;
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
            crate::map_store::provinces::install(&mut world, hash, Some(&directory))
                .map_err(HeadlessError)?;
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
        Self::start_with_candidates(plan, None).await
    }

    /// One config per AI in slot order. Omission selects the default for every seat.
    pub async fn start_with_candidates(
        plan: &HeadlessPlan,
        candidates: Option<&[aoe_ai::Config]>,
    ) -> Result<Self, HeadlessError> {
        Self::start_inner(plan, candidates, None, None, None, false).await
    }

    /// The cut is in source tiles. Its navigation is baked only after clipping.
    pub async fn start_on_region(
        plan: &HeadlessPlan,
        candidates: Option<&[aoe_ai::Config]>,
        cut: Option<aoe_core::TileRect>,
    ) -> Result<Self, HeadlessError> {
        Self::start_on_stage(plan, candidates, cut, None).await
    }

    /// `start_on_region` where every seat plays a civilisation of the catalogue at `civilisations`,
    /// drawn from the plan's seed unless an explicit roster is supplied.
    pub async fn start_on_region_with(
        plan: &HeadlessPlan,
        candidates: Option<&[aoe_ai::Config]>,
        cut: Option<aoe_core::TileRect>,
        civilisations: Option<(&std::path::Path, &[u16])>,
    ) -> Result<Self, HeadlessError> {
        Self::start_inner(plan, candidates, cut, None, civilisations, false).await
    }

    /// `start_on_region` that lays `stage` on the cut instead of settling villages (a saved
    /// state's units and buildings in the cut's own tiles). `plan.seats` must equal
    /// `seat_players(stage).len()`.
    pub async fn start_on_stage(
        plan: &HeadlessPlan,
        candidates: Option<&[aoe_ai::Config]>,
        cut: Option<aoe_core::TileRect>,
        stage: Option<aoe_simulation::StageList>,
    ) -> Result<Self, HeadlessError> {
        Self::start_inner(plan, candidates, cut, stage, None, false).await
    }

    /// `start_on_region_with` that records the whole game (docs/spectator.md), to
    /// watch it while it runs or later.
    /// Call `gameplay().finish_recording()` after the last tick.
    pub async fn start_recorded(
        plan: &HeadlessPlan,
        candidates: Option<&[aoe_ai::Config]>,
        cut: Option<aoe_core::TileRect>,
        civilisations: Option<&std::path::Path>,
        to: &crate::replay::RecordTo,
    ) -> Result<Self, HeadlessError> {
        let (state, service) = Self::launched(
            plan,
            candidates,
            cut,
            None,
            civilisations.map(|path| (path, &[][..])),
        )
        .await?;
        let service = service
            .recorded(to, &plan.package_directory, cut)
            .await
            .map_err(|error| HeadlessError(error.to_string()))?;
        Ok(Self::with_gameplay(&state, service, plan, candidates, false).await)
    }

    /// Save the first AI's inputs from join through the requested decision.
    /// Return the stream and the peak number of units in one observation.
    pub async fn capture_probe(
        plan: &HeadlessPlan,
        decisions: usize,
        tick_limit: u64,
    ) -> Result<(Vec<u8>, usize), HeadlessError> {
        let game = Self::start_inner(plan, None, None, None, None, true).await?;
        for _ in 0..tick_limit {
            game.tick().await?;
            let seats = game.seats.lock().await;
            let probe = seats
                .probe()
                .ok_or_else(|| HeadlessError("missing probe seat".into()))?;
            if probe.decisions() == decisions {
                let bytes =
                    postcard::to_allocvec(probe).map_err(|e| HeadlessError(e.to_string()))?;
                return Ok((bytes, probe.peak_units()));
            }
        }
        Err(HeadlessError(
            "probe did not reach requested decisions".into(),
        ))
    }

    /// Toggle collection around each counted feed and decide, never setup or dispatch.
    pub fn replay_probe(
        bytes: &[u8],
        config: aoe_ai::Config,
        toggle: impl FnMut(),
    ) -> Result<usize, HeadlessError> {
        let probe: super::ai_seats::Probe =
            postcard::from_bytes(bytes).map_err(|e| HeadlessError(e.to_string()))?;
        probe.replay(config, toggle).map_err(HeadlessError)
    }

    async fn start_inner(
        plan: &HeadlessPlan,
        candidates: Option<&[aoe_ai::Config]>,
        cut: Option<aoe_core::TileRect>,
        stage: Option<aoe_simulation::StageList>,
        civilisations: Option<(&std::path::Path, &[u16])>,
        record: bool,
    ) -> Result<Self, HeadlessError> {
        let (state, service) = Self::launched(plan, candidates, cut, stage, civilisations).await?;
        Ok(Self::with_gameplay(&state, service, plan, candidates, record).await)
    }

    /// The match of `plan` with nobody seated.
    async fn launched(
        plan: &HeadlessPlan,
        candidates: Option<&[aoe_ai::Config]>,
        cut: Option<aoe_core::TileRect>,
        stage: Option<aoe_simulation::StageList>,
        civilisations: Option<(&std::path::Path, &[u16])>,
    ) -> Result<(AppState, GameplayService), HeadlessError> {
        if let Some(configs) = candidates {
            if configs.len() != plan.seats.saturating_sub(usize::from(plan.human)) {
                return Err(HeadlessError("expected one candidate per AI seat".into()));
            }
            for config in configs {
                config.validate_against_default().map_err(HeadlessError)?;
            }
        }
        let (state, package) =
            open_source(&plan.package_directory, &plan.map_hash, cut.is_none()).await?;
        let mut rules = match plan.late_game_percent {
            None => MatchRules::default(),
            Some(percent) => MatchRules::new(Some(StartUnits {
                late_game: true,
                late_game_scale: percent,
                ..StartUnits::default()
            }))
            .map_err(|error| HeadlessError(error.to_string()))?,
        }
        .with_seed(plan.seed);
        rules.cut = cut;
        rules.stage = stage;
        if let Some((path, ids)) = civilisations {
            let catalog = crate::civilisations::Catalog::load(path).map_err(HeadlessError)?;
            rules.civilisations = if ids.is_empty() {
                catalog.seats(None, plan.seats).dealt(plan.seed)
            } else {
                let choices: Vec<_> = ids.iter().copied().map(Some).collect();
                catalog
                    .validate(Some(&choices), plan.seats)
                    .map_err(HeadlessError)?;
                catalog.seats(Some(&choices), plan.seats)
            };
        }
        let humans = (0..plan.seats)
            .map(|slot| plan.human && slot == 0)
            .collect();
        let launched = launch(&state, package, humans, rules)
            .await
            .map_err(|(_, message)| HeadlessError(message))?;
        Ok((state, launched.service))
    }

    async fn with_gameplay(
        state: &AppState,
        mut gameplay: GameplayService,
        plan: &HeadlessPlan,
        candidates: Option<&[aoe_ai::Config]>,
        record: bool,
    ) -> Self {
        gameplay.headless = true;
        gameplay.ai_seats.record_orders(plan.record_orders);
        gameplay.probe().time_parts();
        let seats = tokio::sync::Mutex::new(
            SteppedSeats::with_candidates(state, &gameplay, candidates, record).await,
        );
        let human = if plan.human {
            Some(tokio::sync::Mutex::new(human::Human::join(&gameplay).await))
        } else {
            None
        };
        Self {
            seats,
            saved_combat: Vec::new(),
            gameplay,
            human,
            events: Default::default(),
            kept: Default::default(),
            phase_totals: Default::default(),
        }
    }

    /// Advances the scripted clients first, then calls the gameplay tick.
    pub async fn tick(&self) -> Result<(), HeadlessError> {
        if let Some(human) = &self.human {
            human.lock().await.act(&self.gameplay).await;
        }
        let mut seats = self.seats.lock().await;
        let deciding = std::time::Instant::now();
        seats
            .before_tick(&self.gameplay)
            .await
            .map_err(HeadlessError)?;
        self.add_phases([("ai_seats", deciding.elapsed().as_micros() as u64)]);
        self.gameplay.tick().await;
        self.keep().await;
        self.note_events().await
    }

    /// Simulate all units at watched detail for the headless reference benchmark.
    pub async fn watch_all_units(&self) {
        if let Some(human) = &self.human {
            human.lock().await.watch_all = true;
        }
    }

    /// What the person received since the last call (nothing without one). A
    /// socket encodes on its own task, so call this outside the timed tick.
    pub async fn take_delivered(&self) -> Delivered {
        match &self.human {
            Some(human) => human.lock().await.take_delivered().await,
            None => Delivered::default(),
        }
    }

    /// The move orders the person gave so far.
    pub async fn human_orders(&self) -> u64 {
        match &self.human {
            Some(human) => human.lock().await.orders(),
            None => 0,
        }
    }

    /// The fan-out phases since the last call; it drains every phase counter.
    pub fn take_viewer_micros(&self) -> ViewerMicros {
        let phases = self.gameplay.probe().take_phase_micros();
        self.add_phases(phases.iter().map(|(&name, &micros)| (name, micros)));
        let phase = |name: &str| phases.get(name).copied().unwrap_or(0);
        ViewerMicros {
            fanout_wait: phase("fanout_wait"),
            viewers: phase("viewers"),
            frame: phase("frame"),
            session_views: phase("session_views"),
            delivery: phase("delivery"),
        }
    }

    /// The tick phases drained by `take_viewer_micros` since the last call, the parts of the
    /// managers' and columns' phases, and the seats' decisions (`ai_seats`), microseconds: where
    /// the ticks of a run went.
    pub fn take_phase_totals(&self) -> std::collections::BTreeMap<&'static str, u64> {
        self.add_phases(self.gameplay.probe().take_part_micros());
        std::mem::take(&mut *self.phase_totals.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// The longest single span of each part since the last call, microseconds.
    pub fn take_longest_parts(&self) -> std::collections::BTreeMap<&'static str, u64> {
        self.gameplay.probe().take_part_longest()
    }

    fn add_phases(&self, phases: impl IntoIterator<Item = (&'static str, u64)>) {
        let mut totals = self.phase_totals.lock().unwrap_or_else(|e| e.into_inner());
        for (name, micros) in phases {
            *totals.entry(name).or_default() += micros;
        }
    }

    /// The match, to read through `inspect_scale_world`.
    pub fn gameplay(&self) -> &GameplayService {
        &self.gameplay
    }

    /// Offensive orders issued in response to cleared raids, one per raid.
    pub fn ai_counter_attacks(&self) -> u64 {
        self.gameplay.ai_seats.counter_attacks()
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
