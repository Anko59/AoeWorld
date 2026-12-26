//! A live seat advances at its own wall-clock cadence. The game publishes
//! fog-filtered messages with the same bounded delivery it uses for sockets.
//! When a worker is free, the seat folds in its queued messages, thinks, and
//! submits through the socket dispatch. The game takes the ready orders at
//! ordinary intake, and warm-ups delay their orders the same way as for sockets.
mod probe;
mod program;
mod winner;
use super::Stats;
use crate::{AppState, GameplayService, SlotInfo, maps::SeatTerrain, terrain_cache};
use aoe_ai::{Brain, Config as AiConfig, Seat as OrderSeat};
use aoe_core::{PlayerId, TileCoord};
use aoe_protocol::{GameplayClientMessage, GameplayServerMessage};
use aoe_sdk::rules::Civilisation;
use aoe_sdk::{Event, Mirror, Observation, Order, TerrainObservation, ViewPolicy};
pub(in crate::gameplay_match) use probe::Probe;
pub use program::{SeatProgram, SeatReport};
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;
use tokio::{
    sync::{RwLock, mpsc, oneshot},
    task::JoinHandle,
    time::{Instant, MissedTickBehavior},
};

#[cfg(test)]
#[path = "tests/driver.rs"]
mod tests;

/// Bounded socket-style delivery. When full, fan-out sends a later delta
/// against the last delivered baseline, and retains outstanding verdicts.
const SEAT_QUEUE: usize = 4_096;
const CHUNKS_PER_SEAT: usize = 16;

type Chunk = (i32, i32);
type ChunkLoad = JoinHandle<Result<Arc<TerrainObservation>, String>>;
pub(super) type Loaded = (Chunk, Result<Arc<TerrainObservation>, String>);
pub(super) type Messages = Vec<GameplayClientMessage>;

pub(super) struct Seat {
    pub(super) session: u64,
    pub(super) player: PlayerId,
    /// Position among the match's AI seats: the candidate that plays it.
    pub(super) index: usize,
    #[cfg(test)]
    pub(super) fail_decision: bool,
    pub(super) last_command_tick: u64,
    /// The last tick the realm was seen making progress, and what it looked like then.
    pub(super) progress_tick: u64,
    pub(super) progress: Option<[u64; 8]>,
    pub(super) period: u64,
    pub(super) probe: Option<Box<Probe>>,
    /// The seat's own program, which then plays instead of `brain`.
    pub(super) program: Option<Box<program::Running>>,
    /// The join message, for a program that takes the seat over.
    welcome: Option<GameplayServerMessage>,
    receiver: mpsc::Receiver<GameplayServerMessage>,
    mirror: Mirror,
    events: Vec<Event>,
    brain: Brain,
    /// A tournament winner's player, which then decides instead of `brain`.
    winner: Option<winner::Winner>,
    next_sequence: u64,
    last_decision: Option<u64>,
    chunks: Vec<(Chunk, ChunkLoad)>,
}

struct Orders {
    next: u64,
    messages: Messages,
    refused: Vec<Event>,
    focus: Option<Option<(i32, i32)>>,
}

impl OrderSeat for Orders {
    fn focus_view(&mut self, tile: Option<(i32, i32)>) {
        self.focus = Some(tile);
    }

    fn send(&mut self, order: Order) -> u64 {
        let sequence = self.next;
        self.next += 1;
        match order.message(sequence) {
            Some(message) => self.messages.push(message),
            None => self.refused.push(Event::OrderResult {
                sequence,
                result: aoe_sdk::CommandResult::RejectedInvalidDestination,
            }),
        }
        sequence
    }
}

impl Seat {
    pub(super) async fn connect(
        game: &GameplayService,
        slot: SlotInfo,
        stepped: bool,
        config: AiConfig,
        record: bool,
    ) -> Option<Self> {
        let (sender, receiver) = mpsc::channel(SEAT_QUEUE);
        let (session, welcome) = game.join_slot(slot.token, sender).await.ok()?;
        let Some(mut mirror) = Mirror::new(&welcome) else {
            game.disconnect(session).await;
            return None;
        };
        // The same public rules are available to the browser. Snapshot the
        // seat's immutable catalogue under the lock, then project it outside.
        let rules = game
            .world
            .read()
            .await
            .civilisation_rules(slot.player)
            .cloned();
        let probe = record.then(|| Box::new(Probe::new(welcome.clone(), rules.clone())));
        if let Some(rules) = rules {
            mirror.set_civilisation(Civilisation::from_rules(rules));
        }
        let period = game
            .mark_rust_ai(session, stepped, config.decision_hz)
            .await;
        game.dispatch_client_message(session, mirror.first_subscribe())
            .await;
        let mut seat = Self::new(session, receiver, mirror, period, config);
        seat.player = slot.player;
        seat.probe = probe;
        seat.welcome = stepped.then_some(welcome);
        Some(seat)
    }

    fn new(
        session: u64,
        receiver: mpsc::Receiver<GameplayServerMessage>,
        mirror: Mirror,
        period: u64,
        config: AiConfig,
    ) -> Self {
        Self {
            probe: None,
            program: None,
            welcome: None,
            #[cfg(test)]
            fail_decision: false,
            session,
            player: aoe_core::PlayerId(0),
            index: 0,
            receiver,
            mirror,
            events: Vec::new(),
            period,
            brain: Brain::new(config),
            winner: None,
            next_sequence: 1,
            last_decision: None,
            last_command_tick: 0,
            progress_tick: 0,
            progress: None,
            chunks: Vec::new(),
        }
    }

    fn feed(&mut self, loaded: Vec<Loaded>, observation: Option<Observation>) {
        if let Some(probe) = &mut self.probe {
            probe.push(&loaded, &observation);
        }
        // Take the delivery available when the worker starts: acknowledgements
        // (the tick sends a Rust seat no frames). Each depends on its
        // predecessor, so fold them in order up to that point.
        for _ in 0..self.receiver.len() {
            let Ok(message) = self.receiver.try_recv() else {
                break;
            };
            if let Some(probe) = &mut self.probe {
                probe.message(&message);
            }
            self.events.extend(self.mirror.apply(message));
        }
        // The realm as the last decision tick saw it, whole.
        if let Some(observation) = observation {
            self.events.extend(self.mirror.observe(observation));
        }
        for (chunk, result) in loaded {
            self.mirror.insert_observation(chunk, result);
        }
    }

    pub(super) async fn loaded_chunks(&mut self, wait: bool) -> Vec<Loaded> {
        let mut loaded = Vec::new();
        for (chunk, task) in std::mem::take(&mut self.chunks) {
            if wait || task.is_finished() {
                loaded.push((
                    chunk,
                    task.await
                        .map_err(|error| error.to_string())
                        .and_then(|r| r),
                ));
            } else {
                self.chunks.push((chunk, task));
            }
        }
        loaded
    }

    fn wanted_chunks(&mut self) -> Vec<terrain_cache::Key> {
        let available = CHUNKS_PER_SEAT - self.chunks.len();
        if available == 0 {
            return Vec::new();
        }
        self.mirror
            .wanted_chunks(available)
            .into_iter()
            .map(chunk_key)
            .collect()
    }

    pub(super) fn fetch(
        &mut self,
        chunks: &SeatTerrain,
        game: &GameplayService,
        wanted: Vec<terrain_cache::Key>,
    ) {
        for key in wanted {
            let (chunks, game) = (chunks.clone(), game.clone());
            self.chunks.push((
                (key.x, key.y),
                tokio::spawn(async move {
                    chunks
                        .queued(&game, key)
                        .await
                        .map_err(|code| code.to_string())
                }),
            ));
        }
    }

    fn due(&mut self) -> bool {
        let world = self.mirror.world();
        let tick = world.tick();
        if !world.ready() || self.last_decision == Some(tick) {
            return false;
        }
        self.last_decision = Some(tick);
        true
    }

    pub(super) fn think(
        &mut self,
        loaded: Vec<Loaded>,
        observation: Option<Observation>,
        think: impl FnOnce(&mut Self) -> Messages,
    ) -> Round {
        if self.program.is_some() {
            return self.think_outside(loaded, observation);
        }
        self.feed(loaded, observation);
        let messages = if self.due() {
            if let Some(probe) = &mut self.probe {
                probe.decision();
            }
            think(self)
        } else {
            Vec::new()
        };
        Round {
            messages,
            wanted: self.wanted_chunks(),
        }
    }

    // Clock arithmetic depends on the sampled times. Keep game telemetry
    // outside the two functions counted by the instruction probe.
    pub(super) fn timed_decision(&mut self, stats: &Stats) -> Messages {
        let started = thread_cpu();
        let messages = self.decide();
        stats.record(thread_cpu().saturating_sub(started));
        stats.counters(self.session, &self.brain.board.stats, self.mirror.world());
        messages
    }

    fn decide(&mut self) -> Messages {
        #[cfg(test)]
        if self.fail_decision {
            let _ = 1 / std::hint::black_box(0);
        }
        if self.winner.is_some() {
            return self.decide_winner();
        }
        let mut out = Orders {
            next: self.next_sequence,
            messages: Vec::new(),
            refused: Vec::new(),
            focus: None,
        };
        let events = std::mem::take(&mut self.events);
        let view = aoe_ai::sdk_view::DecisionView::new(self.mirror.world());
        self.brain.decide(&view, &events, &mut out);
        self.next_sequence = out.next;
        self.events.extend(out.refused);
        if let Some(tile) = out.focus {
            self.mirror.focus_view(
                tile.map(|(x, y)| TileCoord::new(x, y)),
                ViewPolicy::default(),
            );
        }
        let mut messages: Vec<_> = self.mirror.take_subscribe().into_iter().collect();
        messages.extend(out.messages);
        messages
    }
}

fn chunk_key((hash, (x, y)): ([u8; 32], Chunk)) -> terrain_cache::Key {
    terrain_cache::Key {
        content_hash: hash.iter().map(|byte| format!("{byte:02x}")).collect(),
        x,
        y,
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        for (_, task) in &self.chunks {
            task.abort();
        }
    }
}

pub(super) struct Round {
    pub(super) messages: Messages,
    pub(super) wanted: Vec<terrain_cache::Key>,
}

/// A single pool for live brains and mirror work, separate from the simulation
/// and fan-out. Leave most cores to the game and cap thread count on big hosts.
fn pool() -> Result<&'static rayon::ThreadPool, &'static rayon::ThreadPoolBuildError> {
    static POOL: OnceLock<Result<rayon::ThreadPool, rayon::ThreadPoolBuildError>> = OnceLock::new();
    POOL.get_or_init(|| {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        rayon::ThreadPoolBuilder::new()
            .num_threads((cores / 4).clamp(1, 8))
            .thread_name(|index| format!("aoe-ai-{index}"))
            .panic_handler(|_| tracing::error!("live Rust AI worker panicked"))
            .build()
    })
    .as_ref()
}

#[derive(Clone)]
struct Live {
    active: Weak<RwLock<GameplayService>>,
    world_id: u64,
    chunks: SeatTerrain,
    stats: Arc<Stats>,
}

impl Live {
    async fn new(state: &AppState, game: &GameplayService) -> Self {
        Self {
            active: Arc::downgrade(&state.gameplay),
            world_id: game.world_id(),
            chunks: SeatTerrain::new(state, game).await,
            stats: game.ai_seats.stats.clone(),
        }
    }

    async fn game(&self) -> Option<GameplayService> {
        let active = self.active.upgrade()?;
        let game = active.read().await;
        (game.world_id() == self.world_id).then(|| game.clone())
    }
}

async fn run(
    mut seat: Seat,
    live: Live,
    mut think: impl FnMut(&mut Seat, &Stats) -> Messages + Send + 'static,
) {
    let Ok(pool) = pool() else {
        return;
    };
    let period = Duration::from_secs_f64(1.0 / seat.brain.config.decision_hz.max(0.05));
    // Spread start times, including for a fleet seated all at once.
    let phase = (seat.session % 64 * 23 % 64) as u32;
    let mut timer = tokio::time::interval_at(Instant::now() + period * phase / 64, period);
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        timer.tick().await;
        if seat.receiver.is_closed() {
            break;
        }
        // Wake for a new observation, an acknowledgement or a loaded chunk.
        let observation = match live.game().await {
            Some(game) => game.ai_seats.take(seat.session),
            None => break,
        };
        if observation.is_none()
            && seat.receiver.is_empty()
            && !seat.chunks.iter().any(|(_, job)| job.is_finished())
        {
            continue;
        }
        let loaded = seat.loaded_chunks(false).await;
        let stats = live.stats.clone();
        let (send, ready) = oneshot::channel();
        // One outstanding job per seat. FIFO admits waiting seats before faster
        // ones can submit their next decision. Capture the view on the worker.
        pool.spawn_fifo(move || {
            if seat.receiver.is_closed() {
                return;
            }
            let round = seat.think(loaded, observation, |seat| {
                let session = seat.session;
                let decision = std::panic::AssertUnwindSafe(|| think(seat, &stats));
                // Only this decision is dropped; the realm goes on with the
                // next one. Ending the session left it idle for the match.
                std::panic::catch_unwind(decision).unwrap_or_else(|panic| {
                    if !panic.is::<aoe_ai::sdk_view::QueryLimitExceeded>() {
                        std::panic::resume_unwind(panic);
                    }
                    tracing::error!(session, "AI decision dropped: SDK query limit");
                    Messages::new()
                })
            });
            let _ = send.send((seat, think, round));
        });
        let Ok((returned, callback, round)) = ready.await else {
            // A panic drops the seat receiver and ends the session.
            return;
        };
        seat = returned;
        think = callback;
        let Some(game) = live.game().await else {
            break;
        };
        if !seat.receiver.is_closed() {
            seat.fetch(&live.chunks, &game, round.wanted);
            dispatch(&game, seat.session, round.messages).await;
        }
    }
}

pub(super) async fn dispatch(game: &GameplayService, session: u64, messages: Messages) {
    for message in messages {
        game.dispatch_client_message(session, message).await;
    }
}

impl GameplayService {
    pub(super) async fn seat_ai(&self, state: &AppState) -> usize {
        self.seat_ai_with(state, |_| Seat::timed_decision).await
    }

    async fn seat_ai_with<D>(
        &self,
        state: &AppState,
        mut decision: impl FnMut(PlayerId) -> D,
    ) -> usize
    where
        D: FnMut(&mut Seat, &Stats) -> Messages + Send + 'static,
    {
        if let Err(error) = pool() {
            tracing::error!(%error, "could not start live Rust AI pool");
            return 0;
        }
        let mut players = self.ai_seats.players.lock().await;
        let live = Live::new(state, self).await;
        let mut seated = 0;
        for info in self
            .slot_infos()
            .await
            .into_iter()
            .filter(|slot| !slot.human)
        {
            if !players.contains(&info.player)
                && let Some(seat) = Seat::chosen(self, info, false, false).await
            {
                players.insert(info.player);
                tokio::spawn(run(seat, live.clone(), decision(info.player)));
                seated += 1;
            }
        }
        seated
    }
}

/// CPU time of the calling worker.
#[cfg(unix)]
fn thread_cpu() -> Duration {
    use nix::time::{ClockId, clock_gettime};
    clock_gettime(ClockId::CLOCK_THREAD_CPUTIME_ID).map_or(Duration::ZERO, |time| {
        Duration::new(time.tv_sec().max(0) as u64, time.tv_nsec().max(0) as u32)
    })
}

#[cfg(not(unix))]
fn thread_cpu() -> Duration {
    Duration::ZERO
}
