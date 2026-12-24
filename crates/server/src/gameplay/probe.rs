//! Wall-clock cost of the last tick's fan-out, for the scale benchmark.
use super::GameplayService;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

type World = tokio::sync::RwLock<aoe_simulation::GameWorld>;
static WORLDS: std::sync::Mutex<Vec<std::sync::Weak<World>>> = std::sync::Mutex::new(Vec::new());

pub(super) fn track(world: &std::sync::Arc<World>) {
    let mut worlds = WORLDS.lock().unwrap_or_else(|error| error.into_inner());
    worlds.retain(|world| world.strong_count() > 0);
    worlds.push(std::sync::Arc::downgrade(world));
}

/// Allocation capacities, not RSS: allocator slack, stacks and in-flight work
/// are deliberately left to the process/container measurements.
#[derive(serde::Serialize)]
pub(crate) struct MemoryUsage {
    worlds: usize,
    world_references: usize,
    sessions: usize,
    tick: u64,
    units: usize,
    snapshot_bytes: usize,
    snapshot_chunks: usize,
    prepared_atlas_entries: usize,
    walk_cache: CacheUsage,
    portal_cache: CacheUsage,
    resource_cache: CacheUsage,
    route_cache: CacheUsage,
}

#[derive(Default, serde::Serialize)]
struct CacheUsage {
    entries: usize,
    retained_bytes: usize,
}

#[derive(Default)]
pub(super) struct FanoutProbe {
    nanos: [AtomicU64; 4],
    /// Cumulative frame builds and changed ids visited, including removals.
    /// Initial builds visit every unit; retained frames visit only dirty ids.
    unit_frames: AtomicU64,
    unit_frame_units: AtomicU64,
    /// Of those, units converted afresh and units whose state changed.
    unit_frame_converted: AtomicU64,
    unit_frame_changed: AtomicU64,
    /// The last delivered tick's frame, which the next frame diffs against,
    /// and the numbering of frames.
    last_frame: std::sync::Mutex<Option<std::sync::Arc<super::frame::UnitFrame>>>,
    generations: AtomicU64,
    /// Told when a tick's frame is kept.
    kept: tokio::sync::Notify,
    /// The sessions pass runs as three passes, one per kind of session.
    split_kinds: std::sync::atomic::AtomicBool,
}

impl GameplayService {
    /// Builds the sessions as sequential passes (Rust seats, humans, ordinary
    /// AIs), each timed; off by default, for the game score's reading.
    pub fn set_split_fanout_kinds(&self, split: bool) {
        self.fanout_probe
            .split_kinds
            .store(split, Ordering::Relaxed);
    }
}

impl FanoutProbe {
    pub(super) fn split_kinds(&self) -> bool {
        self.split_kinds.load(Ordering::Relaxed)
    }

    /// Records the phases in order: per-viewer state, the shared unit frame,
    /// the per-session views, and delivery under the session lock.
    pub(super) fn record(&self, phases: [Duration; 4]) {
        for (slot, phase) in self.nanos.iter().zip(phases) {
            slot.store(phase.as_nanos() as u64, Ordering::Relaxed);
        }
    }
}

impl FanoutProbe {
    /// Takes the last frame (a failed fan-out leaves none, so the next frame
    /// compares every unit) and a fresh frame number.
    pub(super) fn take_last_frame(&self) -> (Option<std::sync::Arc<super::frame::UnitFrame>>, u64) {
        let last = self
            .last_frame
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        (last, self.generations.fetch_add(1, Ordering::Relaxed) + 1)
    }

    #[cfg(test)]
    pub(super) fn last_generation(&self) -> Option<u64> {
        let last = self
            .last_frame
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        last.as_ref().map(|frame| frame.generation())
    }

    pub(super) fn keep_frame(&self, frame: std::sync::Arc<super::frame::UnitFrame>) {
        *self
            .last_frame
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(frame);
        self.kept.notify_waiters();
    }

    /// Reads the frame of the last tick, unless a broadcast is using it: the
    /// next frame takes it whole, so it is lent and never shared.
    pub(super) fn with_last_frame<R>(
        &self,
        read: impl FnOnce(&super::frame::UnitFrame) -> R,
    ) -> Option<R> {
        self.last_frame
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .as_deref()
            .map(read)
    }

    /// Waits for the frame of `tick`, the one the caller's guard on the world
    /// holds in place; the broadcast that has it works under a guard of its own.
    pub(super) async fn frame_of(&self, tick: aoe_core::Tick) {
        // Listen before looking, so that a frame kept in between is not missed.
        let kept = self.kept.notified();
        if self.with_last_frame(|frame| frame.tick()) != Some(tick) {
            // A failed pass keeps none: the camera then gets a snapshot.
            let _ = tokio::time::timeout(Duration::from_millis(100), kept).await;
        }
    }

    pub(super) fn record_unit_frame(&self, units: usize, (converted, changed): (usize, usize)) {
        self.unit_frames.fetch_add(1, Ordering::Relaxed);
        self.unit_frame_converted
            .fetch_add(converted as u64, Ordering::Relaxed);
        self.unit_frame_changed
            .fetch_add(changed as u64, Ordering::Relaxed);
        self.unit_frame_units
            .fetch_add(units as u64, Ordering::Relaxed);
    }
}

/// Milliseconds the last tick spent after the simulation advanced.
#[derive(Clone, Copy, Debug, Default)]
pub struct FanoutTiming {
    pub viewers_ms: f64,
    pub frame_ms: f64,
    pub sessions_ms: f64,
    pub deliver_ms: f64,
}

impl FanoutTiming {
    /// Reading the world: everything but handing views to the sessions.
    pub fn build_ms(&self) -> f64 {
        self.viewers_ms + self.frame_ms + self.sessions_ms
    }
}

impl GameplayService {
    /// Read-only inspection for the in-process scale driver, outside tick
    /// timing. No game state or transport authority can be changed here.
    pub async fn inspect_scale_world<R>(
        &self,
        inspect: impl FnOnce(&aoe_simulation::GameWorld) -> R,
    ) -> R {
        let world = self.world.read().await;
        inspect(&world)
    }

    /// From now on a person plays who has no realm and looks at nothing: every realm lives by the
    /// simpler rules of land nobody watches. For measurements and the AI league (docs/ai-league.md).
    pub async fn play_unwatched(&self) {
        let nobody = aoe_core::PlayerId(u16::MAX);
        self.world.write().await.set_human_seats(&[nobody]);
    }

    /// Turns a probe row on for a measurement (`UnwatchedProbe`, #1370 B0);
    /// a real game never does.
    pub async fn set_unwatched_probe(&self, probe: aoe_simulation::UnwatchedProbe) {
        self.world.write().await.set_unwatched_probe(probe);
    }

    pub async fn set_replay_march(&self, ticks: u64, approach: u32) {
        let mut world = self.world.write().await;
        world.set_column_turn(ticks);
        world.set_local_approach(approach);
    }

    pub(crate) async fn memory_usage(&self) -> MemoryUsage {
        let worlds = WORLDS
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .filter(|world| world.strong_count() > 0)
            .count();
        let world = self.world.read().await;
        let mut usage = MemoryUsage {
            worlds,
            world_references: std::sync::Arc::strong_count(&self.world),
            sessions: self.sessions.lock().await.len(),
            tick: world.tick().0,
            units: world.unit_count(),
            snapshot_bytes: 0,
            snapshot_chunks: 0,
            prepared_atlas_entries: 0,
            walk_cache: CacheUsage::default(),
            portal_cache: CacheUsage::default(),
            resource_cache: {
                let (entries, retained_bytes) = world.resource_cache_usage();
                CacheUsage {
                    entries,
                    retained_bytes,
                }
            },
            route_cache: {
                let cache = world.navigation_cache_usage();
                CacheUsage {
                    entries: cache.entries,
                    retained_bytes: cache.retained_bytes,
                }
            },
        };
        if let aoe_simulation::Terrain::Map { generator, .. } = world.terrain() {
            (usage.snapshot_bytes, usage.snapshot_chunks) = generator.static_navigation_usage();
            usage.prepared_atlas_entries = generator.prepared_navigation_entries();
            let (retained_bytes, entries) = generator.walk_cache_usage();
            usage.walk_cache = CacheUsage {
                entries,
                retained_bytes,
            };
            let (retained_bytes, entries) = generator.portal_cache_usage();
            usage.portal_cache = CacheUsage {
                entries,
                retained_bytes,
            };
        }
        usage
    }

    /// Direct benchmarks drain the same phase spans as `/match/stats` after
    /// each tick. Navigation spans are inclusive and can overlap in parallel.
    pub fn take_tick_phase_micros(&self) -> std::collections::BTreeMap<&'static str, u64> {
        self.probe.take_phase_micros()
    }

    /// Cumulative frame builds and unit ids visited since the match began.
    pub fn unit_frame_passes(&self) -> (u64, u64) {
        (
            self.fanout_probe.unit_frames.load(Ordering::Relaxed),
            self.fanout_probe.unit_frame_units.load(Ordering::Relaxed),
        )
    }

    /// Cumulative units the frames converted afresh and units they marked
    /// changed (the rest kept last tick's state and skip session diffs).
    pub fn unit_frame_work(&self) -> (u64, u64) {
        (
            self.fanout_probe
                .unit_frame_converted
                .load(Ordering::Relaxed),
            self.fanout_probe.unit_frame_changed.load(Ordering::Relaxed),
        )
    }

    pub fn last_fanout_timing(&self) -> FanoutTiming {
        let ms = |i: usize| self.fanout_probe.nanos[i].load(Ordering::Relaxed) as f64 / 1e6;
        FanoutTiming {
            viewers_ms: ms(0),
            frame_ms: ms(1),
            sessions_ms: ms(2),
            deliver_ms: ms(3),
        }
    }
}

#[path = "probe/tests.rs"]
#[cfg(test)]
mod tests;
