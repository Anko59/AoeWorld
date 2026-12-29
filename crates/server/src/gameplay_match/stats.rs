//! Per-tick timing of the running match, read by the scale harness
//! (`GET /match/stats`, admin secret). Recording is a lock and a push per
//! tick; nothing here reads simulation state beyond a unit count.
use crate::AppState;
use axum::{Json, extract::State, http::HeaderMap, http::StatusCode};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

pub(crate) mod clock;
mod machine;
pub(crate) mod phases;
mod summary;
pub(crate) mod telemetry;

/// Ticks kept (100 minutes at 20 Hz); older ones are dropped.
pub(crate) const MAX_RECORDS: usize = 120_000;

/// What `GameplayService::tick` learned about itself, handed to `run_ticks`.
#[derive(Debug, Default)]
pub struct TickProbe {
    advance_micros: AtomicU64,
    orders: AtomicU64,
    planning_micros: AtomicU64,
    planning_started: Mutex<Option<std::time::Instant>>,
    /// Land regions searched since the match began, and in the last tick.
    land_total: AtomicU64,
    land_searched: AtomicU64,
    phases: phases::Phases,
    /// Absent on a live server, which then opens none of these spans.
    parts: std::sync::OnceLock<phases::Parts>,
}

impl TickProbe {
    /// The names a sample can have: all but `other`, which has no samples of
    /// its own.
    pub(crate) fn phase_names() -> &'static [&'static str] {
        let names: &'static [&'static str] = &phases::NAMES;
        &names[..phases::OTHER]
    }

    pub(crate) fn take_phase_micros(&self) -> std::collections::BTreeMap<&'static str, u64> {
        self.phases.drain().values().collect()
    }

    /// Times the parts of the managers' and the columns' phases from now on.
    pub(crate) fn time_parts(&self) {
        let _ = self.parts.set(phases::Parts::default());
    }

    /// Microseconds per part since the last call; none unless `time_parts`.
    pub(crate) fn take_part_micros(&self) -> std::collections::BTreeMap<&'static str, u64> {
        self.parts
            .get()
            .map(phases::Parts::drain)
            .unwrap_or_default()
    }

    /// The longest single span of each part since the last call, microseconds.
    pub(crate) fn take_part_longest(&self) -> std::collections::BTreeMap<&'static str, u64> {
        self.parts
            .get()
            .map(phases::Parts::drain_longest)
            .unwrap_or_default()
    }

    pub(crate) fn record(&self, advance: Duration, orders: usize) {
        self.advance_micros
            .store(advance.as_micros() as u64, Ordering::Relaxed);
        self.orders.store(orders as u64, Ordering::Relaxed);
    }

    /// `total` counts since the match began, or since its caches were reset.
    pub(crate) fn searched(&self, total: u64) {
        let before = self.land_total.swap(total, Ordering::Relaxed);
        self.land_searched
            .store(total.saturating_sub(before), Ordering::Relaxed);
    }

    pub(crate) fn phase(&self, name: &'static str, elapsed: Duration) {
        self.phases.record(name, elapsed);
    }

    fn read(&self) -> (u64, u64) {
        (
            self.advance_micros.load(Ordering::Relaxed),
            self.orders.load(Ordering::Relaxed),
        )
    }
}

impl aoe_map::NavigationProbe for TickProbe {
    fn begin(&self, phase: aoe_map::NavigationPhase) -> Box<dyn aoe_map::NavigationSpan> {
        Box::new(self.phases.span(phase.name()))
    }
}

impl aoe_simulation::PlanningProbe for TickProbe {
    fn fine_spans(&self) -> bool {
        false
    }
    fn movement_span(&self, name: &'static str) -> Option<Box<dyn aoe_map::NavigationSpan>> {
        if aoe_simulation::PLANNING_SPANS.contains(&name) {
            return Some(Box::new(self.phases.span(name)));
        }
        Some(Box::new(self.parts.get()?.span(name)?))
    }
    fn cache_span(&self) -> Option<Box<dyn aoe_map::NavigationSpan>> {
        Some(Box::new(self.phases.span("route_cache")))
    }
    fn begin(&self) {
        if let Ok(mut started) = self.planning_started.lock() {
            *started = Some(std::time::Instant::now());
        }
    }
    fn end(&self) {
        if let Ok(mut started) = self.planning_started.lock()
            && let Some(started) = started.take()
        {
            self.planning_micros
                .fetch_add(started.elapsed().as_micros() as u64, Ordering::Relaxed);
        }
    }
}

/// One tick: tick, total/sim/late microseconds, orders, units, missed,
/// planning microseconds, and named phase microseconds. Navigation spans are
/// inclusive (terrain can be nested in portals, hierarchy and planning).
#[derive(Clone, Serialize)]
pub(crate) struct TickRecord(u64, u64, u64, u64, u64, u64, u8, u64, phases::Micros);

#[derive(Default)]
struct Inner {
    world_id: u64,
    /// Sequence number of the oldest kept record.
    first: u64,
    records: VecDeque<TickRecord>,
    extra_phase_bytes: usize,
    times: VecDeque<std::time::Instant>,
    missed: u64,
}

#[derive(Default)]
pub struct TickStats {
    inner: Mutex<Inner>,
}

#[derive(Serialize)]
pub(crate) struct StatsPage {
    /// Pass back as `since` to continue.
    next: u64,
    missed_total: u64,
    /// See `TickRecord` for the column order and inclusive span semantics.
    ticks: Vec<TickRecord>,
}

impl TickStats {
    pub(crate) fn storage_bytes(&self) -> usize {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.records.capacity() * size_of::<TickRecord>()
            + inner.times.capacity() * size_of::<std::time::Instant>()
            + inner.extra_phase_bytes
    }

    /// Records a finished tick. `total` is the whole tick (orders, simulation
    /// and fan-out), `late` how long after its schedule it started.
    pub(crate) fn record(
        &self,
        (world_id, tick): (u64, u64),
        total: Duration,
        late: Duration,
        period: Duration,
        probe: &TickProbe,
        units: usize,
    ) {
        let (sim, orders) = probe.read();
        let missed = late > period || total > period;
        let Ok(mut inner) = self.inner.lock() else {
            return;
        };
        // A replacement match restarts its tick sequence. Keep the public
        // record cursor monotonic while discarding the previous game's window.
        if inner.world_id != world_id || inner.records.back().is_some_and(|record| record.0 >= tick)
        {
            inner.world_id = world_id;
            inner.first += inner.records.len() as u64;
            inner.records.clear();
            inner.extra_phase_bytes = 0;
            inner.times.clear();
        }
        inner.missed += u64::from(missed);
        let phases = probe.phases.drain();
        let planning = probe.planning_micros.swap(0, Ordering::Relaxed);
        if total > Duration::from_millis(200) {
            let land_searched = probe.land_searched.load(Ordering::Relaxed);
            tracing::warn!(tick, total_us = total.as_micros() as u64, sim_us = sim,
                planning_us = planning, orders, units, land_searched, phases_us = ?phases,
                "slow gameplay tick");
        }
        inner.times.push_back(std::time::Instant::now());
        inner.extra_phase_bytes += phases.extra_bytes();
        inner.records.push_back(TickRecord(
            tick,
            total.as_micros() as u64,
            sim,
            late.as_micros() as u64,
            orders,
            units as u64,
            u8::from(missed),
            planning,
            phases,
        ));
        if inner.records.len() > MAX_RECORDS {
            if let Some(record) = inner.records.pop_front() {
                inner.extra_phase_bytes -= record.8.extra_bytes();
            }
            inner.times.pop_front();
            inner.first += 1;
        }
    }

    pub(crate) fn page(&self, since: u64) -> StatsPage {
        let Ok(inner) = self.inner.lock() else {
            return StatsPage {
                next: since,
                missed_total: 0,
                ticks: Vec::new(),
            };
        };
        let skip = since.saturating_sub(inner.first) as usize;
        StatsPage {
            next: inner.first + inner.records.len() as u64,
            missed_total: inner.missed,
            ticks: inner.records.iter().skip(skip).cloned().collect(),
        }
    }
}

impl crate::AppState {
    /// Records the tick `gameplay` just ran, scheduled for `scheduled` and
    /// started at `started`; a missed deadline is counted for `/health`.
    pub(crate) async fn observe_tick(
        &self,
        gameplay: &crate::GameplayService,
        scheduled: tokio::time::Instant,
        started: tokio::time::Instant,
    ) {
        let late = started.duration_since(scheduled);
        let observed = std::time::Instant::now();
        let (tick, units) = gameplay.tick_and_units().await;
        let probe = gameplay.probe();
        probe.phase("observation_lock", observed.elapsed());
        let total = started.elapsed();
        self.tick_stats.record(
            (gameplay.world_id(), tick),
            total,
            late,
            self.tick_period,
            &probe,
            units,
        );
        if late > self.tick_period || total > self.tick_period {
            self.tick_deadline_misses.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct StatsQuery {
    #[serde(default)]
    since: u64,
}

/// `GET /match/stats?since=n`: the per-tick timing records from sequence `n`.
pub(super) async fn match_stats(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum::extract::Query(query): axum::extract::Query<StatsQuery>,
) -> Result<Json<StatsPage>, (StatusCode, String)> {
    super::authorize(&state, &headers)?;
    Ok(Json(state.tick_stats.page(query.since)))
}

#[cfg(test)]
mod tests;
