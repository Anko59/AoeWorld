//! Rust AI seats played inside the server (`AOE_AI_RUNTIME=rust`).
//!
//! A seat joins its slot like a socket client (`join_slot`, with an in-memory
//! queue instead of a socket), sees the same fog-filtered message stream,
//! keeps an `aoe_sdk::Mirror` of it and sends its orders through the same
//! dispatch as a socket client's requests. The live tick takes ready orders
//! without waiting for a seat. Replaying a match uses its recorded orders,
//! since live order arrival depends on wall-clock timing.
use crate::{AppState, GameplayService, config::AiRuntime};
use aoe_core::PlayerId;
use aoe_protocol::CommandResult;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
};

mod driver;
mod levels;
pub(super) use driver::Probe;
pub use driver::{SeatProgram, SeatReport};
mod stepped;
pub(super) use stepped::{SteppedSeats, seat_label};

/// One order an in-process seat had applied.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AppliedOrder {
    /// The tick the order was applied on.
    pub tick: u64,
    pub player: PlayerId,
    pub sequence: u64,
    pub result: CommandResult,
    /// The order as the simulation received it.
    pub order: String,
}

struct SeatStats {
    counters: std::collections::BTreeMap<String, u64>,
    mirror_bytes: usize,
}

/// Decisions made and the CPU they cost on the AI workers.
#[derive(Default)]
pub(super) struct Stats {
    decisions: AtomicU64,
    cpu_nanos: AtomicU64,
    /// Each seat's own counters (the Python AI's `board.stats`), by session.
    seats: std::sync::Mutex<std::collections::BTreeMap<u64, SeatStats>>,
}

impl Stats {
    /// Keeps the latest counters of a seat's brain, for `/admin/perf`.
    pub(super) fn counters(
        &self,
        session: u64,
        stats: &std::collections::BTreeMap<String, u64>,
        world: &aoe_sdk::World,
    ) {
        let mirror_bytes = world.mirror_storage_bytes();
        self.seats
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(
                session,
                SeatStats {
                    counters: stats.clone(),
                    mirror_bytes,
                },
            );
    }
    pub(super) fn record(&self, cpu: std::time::Duration) {
        self.decisions.fetch_add(1, Ordering::Relaxed);
        self.cpu_nanos
            .fetch_add(cpu.as_nanos() as u64, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(crate) struct AiSeats {
    /// Slots started live, guarded only during seating.
    players: tokio::sync::Mutex<BTreeSet<PlayerId>>,
    pub(crate) arena: tokio::sync::Mutex<Option<SteppedSeats>>,
    log: Arc<std::sync::Mutex<Vec<AppliedOrder>>>,
    /// Keep the log when the headless driver requests it.
    record_orders: AtomicBool,
    stats: Arc<Stats>,
    /// A later seating attempt can create a second pool, even when it
    /// starts no seats. Keep each live catalog visible without pinning it.
    terrain_bytes: std::sync::Mutex<Vec<Weak<AtomicUsize>>>,
    /// The latest observation built for each seat, by session, until the
    /// seat's next decision takes it.
    observations: std::sync::Mutex<std::collections::BTreeMap<u64, aoe_sdk::Observation>>,
    /// Buildings whose remembered state changed since each seat's last
    /// observation, by session.
    buildings: std::sync::Mutex<std::collections::BTreeMap<u64, aoe_simulation::IdList>>,
    /// The AI chosen for a seat; a seat that is not here plays today's.
    chosen: std::sync::Mutex<std::collections::BTreeMap<PlayerId, &'static aoe_ai::levels::Entry>>,
}

impl AiSeats {
    pub(super) fn decisions(&self) -> u64 {
        self.stats.decisions.load(Ordering::Relaxed)
    }

    /// Keeps the observations the tick built; a seat that has not yet taken
    /// its last one loses it to the newer.
    pub(crate) fn offer(&self, built: Vec<(u64, aoe_sdk::Observation)>) {
        let mut held = self
            .observations
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        for (session, mut seen) in built {
            // The newer view replaces the older, but not the building changes
            // the older carried and the seat never took.
            if let Some(older) = held.remove(&session) {
                seen.absorb(older);
            }
            held.insert(session, seen);
        }
    }

    /// Notes buildings whose state the seat has not yet been told.
    pub(crate) fn note_buildings(&self, session: u64, ids: &aoe_simulation::IdList) {
        self.buildings
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .entry(session)
            .or_default()
            .extend(ids);
    }

    /// The buildings noted since the last take, now told.
    pub(crate) fn take_buildings(&self, session: u64) -> aoe_simulation::IdList {
        self.buildings
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&session)
            .unwrap_or_default()
    }

    /// The seat's latest observation, if the tick built one since its last.
    pub(crate) fn forget(&self, session: u64) {
        self.buildings
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&session);
        drop(self.take(session));
        if let Some(stats) = self
            .stats
            .seats
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_mut(&session)
        {
            stats.mirror_bytes = 0;
        }
    }

    pub(crate) fn take(&self, session: u64) -> Option<aoe_sdk::Observation> {
        self.observations
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&session)
    }

    /// The applied-order log, kept only in test builds and in a headless
    /// match that asked for it: a live match would serialize every AI order on
    /// the tick path for nobody to read.
    pub(crate) fn log_handle(&self) -> Option<Arc<std::sync::Mutex<Vec<AppliedOrder>>>> {
        (cfg!(test) || self.record_orders.load(Ordering::Relaxed)).then(|| self.log.clone())
    }
    pub(super) fn record_orders(&self, on: bool) {
        self.record_orders.store(on, Ordering::Relaxed);
    }

    /// The orders applied since the last call.
    pub(super) fn take_orders(&self) -> Vec<AppliedOrder> {
        std::mem::take(&mut *self.log.lock().unwrap_or_else(|error| error.into_inner()))
    }

    pub(super) fn counter_attacks(&self) -> u64 {
        use aoe_ai::play::combat::COUNTER_ATTACKS_LAUNCHED;
        self.stats
            .seats
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .values()
            .filter_map(|stats| stats.counters.get(COUNTER_ATTACKS_LAUNCHED))
            .sum()
    }
}

/// Records an order an in-process seat had applied (test builds only, see
/// `log_handle`).
pub(crate) fn record(log: &std::sync::Mutex<Vec<AppliedOrder>>, order: AppliedOrder) {
    log.lock()
        .unwrap_or_else(|error| error.into_inner())
        .push(order);
}

impl GameplayService {
    /// Every order an in-process seat had applied, in application order.
    pub(crate) fn ai_order_log(&self) -> Vec<AppliedOrder> {
        self.ai_seats
            .log
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    /// Gives the scripted headless human a game-time order budget.
    pub(crate) async fn start_command_clock(&self, session: u64) {
        let tick = self.world.read().await.tick().0;
        if let Some(session) = self.sessions.lock().await.get_mut(&session) {
            session.command_tick = Some(tick);
        }
    }

    /// The Rust AI's cost over the match. The former tick waits are
    /// reported as zero: feed, terrain fetching and decisions are off tick.
    pub(crate) fn rust_ai_perf(&self) -> Value {
        let stats = &self.ai_seats.stats;
        let load = |value: &AtomicU64| value.load(Ordering::Relaxed);
        let no_wait = json!({"calls": 0, "wall_us_per_tick": 0.0});
        json!({
            "decisions": load(&stats.decisions),
            "cpu_ms": load(&stats.cpu_nanos) as f64 / 1e6,
            "tick_thread": {
                "cpu_us_per_tick": 0.0,
                "instructions_per_tick": 0,
                "feed": no_wait,
                "chunk_waits": no_wait,
                "join": no_wait,
                "settle": no_wait,
            },
            "seats": stats.seats.lock().unwrap_or_else(|error| error.into_inner()).values().map(|s| &s.counters).collect::<Vec<_>>(),
        })
    }
}

/// Seats every non-human slot of the state's current match in process and
/// returns how many; with `Python` it seats none (the Python hosts join over
/// the socket instead).
pub(crate) async fn play_ai_seats(state: &AppState, runtime: AiRuntime) -> usize {
    if runtime != AiRuntime::Rust {
        return 0;
    }
    let gameplay = state.gameplay.read().await.clone();
    if crate::gameplay::arena::enabled() {
        let mut arena = gameplay.ai_seats.arena.lock().await;
        if arena.is_some() {
            return 0;
        }
        let seats = SteppedSeats::new(state, &gameplay).await;
        let count = seats.len();
        *arena = Some(seats);
        count
    } else {
        gameplay.seat_ai(state).await
    }
}

impl AiSeats {
    pub(crate) fn terrain_counter(&self) -> Arc<AtomicUsize> {
        let bytes = Arc::new(AtomicUsize::new(0));
        let mut counters = self.terrain_bytes.lock().unwrap_or_else(|e| e.into_inner());
        counters.retain(|c| c.strong_count() > 0);
        counters.push(Arc::downgrade(&bytes));
        bytes
    }

    /// Last completed decision per seat, plus the live public catalogs.
    pub(crate) fn mirror_storage(&self) -> (usize, usize) {
        let terrain = self
            .terrain_bytes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter_map(Weak::upgrade)
            .map(|bytes| bytes.load(Ordering::Relaxed))
            .sum();
        let mirrors = self
            .stats
            .seats
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .map(|s| s.mirror_bytes)
            .sum();
        (mirrors, terrain)
    }

    /// Only pending observations here. Once taken they belong to the seat.
    pub(crate) fn observation_storage(&self) -> (usize, usize) {
        use crate::gameplay::probe::memory::{fog, tree, vector};
        let held = self.observations.lock().unwrap_or_else(|e| e.into_inner());
        let mut bytes = tree(&held);
        for view in held.values() {
            bytes += vector(&view.units)
                + vector(&view.buildings)
                + vector(&view.building_removals)
                + vector(&view.players)
                + vector(&view.move_queues)
                + vector(&view.animals)
                + vector(&view.projectiles)
                + view.fog.as_ref().map_or(0, fog);
            if let Some(aoe_sdk::ResourceObservation::Changes(changes)) = &view.resources {
                bytes += vector(changes);
            }
        }
        (held.len(), bytes)
    }
}
