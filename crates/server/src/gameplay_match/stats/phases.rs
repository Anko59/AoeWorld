//! Fixed storage per tick: profiling must not allocate a tree for every sample.
use serde::{Serialize, Serializer, ser::SerializeMap};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::{Duration, Instant};

pub(crate) const NAMES: [&str; 57] = [
    "sessions",
    "world_lock",
    "orders",
    "movement",
    "spacing",
    "wildlife",
    "combat",
    "construction",
    "gathering",
    "research_training",
    "steward_economy",
    "building_memory",
    "changed",
    "resource_journal",
    "fanout_wait",
    "viewers",
    "frame",
    "nearby",
    "session_views",
    "observations",
    "delivery",
    "resources",
    "observation_lock",
    "terrain",
    "walk_cache",
    "portals",
    "portal_costs",
    "components",
    "hierarchy",
    "pocket",
    "route_cache",
    "terrain_point",
    "prefetch",
    "search",
    "plan_serve",
    "plan_fast",
    "plan_fair",
    "plan_ahead",
    "propose",
    "apply_loop",
    "vision_flush",
    "group_prepare",
    "group_propose",
    "group_apply",
    "attack_position_search",
    "index_chunks",
    "ride_verdicts",
    "ride_place",
    "ride_doze",
    "columns",
    "columns_assemble",
    "columns_look",
    "columns_propose",
    "columns_apply",
    "engage_look",
    "engage_resume",
    "other",
];
/// The last name: the phases of a tick recorded under a name not listed above.
pub(super) const OTHER: usize = NAMES.len() - 1;

fn listed(name: &str) -> Option<usize> {
    NAMES.iter().position(|key| *key == name)
}

type Counters = Arc<[AtomicU64; NAMES.len()]>;

#[derive(Debug)]
pub(super) struct Phases(Counters);

impl Default for Phases {
    fn default() -> Self {
        Self(Arc::new(std::array::from_fn(|_| AtomicU64::new(0))))
    }
}

impl Phases {
    /// A phase of the tick. One that is not listed still counts, in `other`,
    /// so no recorded time is lost. The names need not add up to the tick: a
    /// listed one nested in another overlaps it, and work between two phases
    /// is in none.
    pub(super) fn record(&self, name: &'static str, elapsed: Duration) {
        self.add(listed(name).unwrap_or(OTHER), elapsed);
    }
    fn add(&self, at: usize, elapsed: Duration) {
        // Individual index updates can take less than a microsecond. Round
        // only their accumulated tick total, rather than losing each one.
        self.0[at].fetch_add(elapsed.as_nanos() as u64, Ordering::Relaxed);
    }
    pub(super) fn drain(&self) -> Micros {
        Micros::new(std::array::from_fn(|at| {
            self.0[at].swap(0, Ordering::Relaxed) / 1_000
        }))
    }
    pub(super) fn span(&self, name: &'static str) -> Measurement {
        Measurement {
            counters: self.0.clone(),
            name,
            started: Instant::now(),
        }
    }
}

/// Keep the 120,000-tick history inline at four bytes per phase. A phase
/// beyond 71 minutes retains the full counters, with identical wire values.
#[derive(Clone)]
pub(super) struct Micros {
    values: [u32; NAMES.len()],
    wide: Option<Box<[u64; NAMES.len()]>>,
}
impl Default for Micros {
    fn default() -> Self {
        Self::new([0; NAMES.len()])
    }
}
impl Micros {
    fn new(raw: [u64; NAMES.len()]) -> Self {
        let wide = raw
            .iter()
            .any(|&us| us > u64::from(u32::MAX))
            .then(|| Box::new(raw));
        Self {
            values: raw.map(|us| us as u32),
            wide,
        }
    }

    pub(super) fn values(&self) -> impl Iterator<Item = (&'static str, u64)> + '_ {
        NAMES.iter().copied().enumerate().map(|(i, name)| {
            let us = self
                .wide
                .as_ref()
                .map_or_else(|| u64::from(self.values[i]), |v| v[i]);
            (name, us)
        })
    }

    pub(super) fn extra_bytes(&self) -> usize {
        self.wide.as_deref().map_or(0, std::mem::size_of_val)
    }
}
impl Serialize for Micros {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(NAMES.len()))?;
        for (name, value) in self.values() {
            map.serialize_entry(name, &value)?;
        }
        map.end()
    }
}
impl std::fmt::Debug for Micros {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map()
            .entries(self.values().filter(|(_, value)| *value != 0))
            .finish()
    }
}

pub(super) struct Measurement {
    counters: Counters,
    name: &'static str,
    started: Instant,
}
impl aoe_map::NavigationSpan for Measurement {}
impl Drop for Measurement {
    fn drop(&mut self) {
        // A span runs inside a listed phase: in `other` it would count twice.
        if let Some(at) = listed(self.name) {
            Phases(self.counters.clone()).add(at, self.started.elapsed());
        }
    }
}

/// The parts of a phase that only a headless game times: they never enter the
/// record of a tick, so a live match keeps neither their clocks nor their room.
/// Of each part the time in all and that of its longest span, in nanoseconds.
#[derive(Clone, Debug)]
pub(super) struct Parts(Arc<[[AtomicU64; 2]]>);

fn part_names() -> impl Iterator<Item = &'static str> {
    aoe_simulation::STEWARD_SPANS
        .into_iter()
        .chain(aoe_simulation::COLUMN_SPANS)
        .chain(aoe_simulation::COMBAT_SPANS)
        .chain(aoe_simulation::GATHER_SPANS)
        .chain(aoe_simulation::SPACING_SPANS)
        // The scouts' whole turn of a tick, one span: the longest is the worst tick.
        .chain([aoe_simulation::ISSUER_SPANS[aoe_simulation::OrderIssuer::AutoScout as usize]])
}

impl Default for Parts {
    fn default() -> Self {
        Self(part_names().map(|_| Default::default()).collect())
    }
}

impl Parts {
    pub(super) fn span(&self, name: &str) -> Option<PartSpan> {
        Some(PartSpan {
            at: part_names().position(|part| part == name)?,
            parts: self.clone(),
            started: Instant::now(),
        })
    }
    /// Rounded once for the whole stretch: many parts take under a microsecond.
    pub(super) fn drain(&self) -> std::collections::BTreeMap<&'static str, u64> {
        self.take(0)
    }
    /// The longest single span of each part since the last call.
    pub(super) fn drain_longest(&self) -> std::collections::BTreeMap<&'static str, u64> {
        self.take(1)
    }
    fn take(&self, at: usize) -> std::collections::BTreeMap<&'static str, u64> {
        part_names()
            .zip(self.0.iter())
            .map(|(name, nanos)| (name, nanos[at].swap(0, Ordering::Relaxed) / 1_000))
            .collect()
    }
}

pub(super) struct PartSpan {
    parts: Parts,
    at: usize,
    started: Instant,
}
impl aoe_map::NavigationSpan for PartSpan {}
impl Drop for PartSpan {
    fn drop(&mut self) {
        let nanos = self.started.elapsed().as_nanos() as u64;
        let [all, longest] = &self.parts.0[self.at];
        all.fetch_add(nanos, Ordering::Relaxed);
        longest.fetch_max(nanos, Ordering::Relaxed);
    }
}
