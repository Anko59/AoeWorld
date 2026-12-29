//! Aggregation of a run's records into the JSON report.
use crate::perf_scale::stats::{Series, round};
use serde_json::{Value, json};

/// One server tick as `GET /match/stats` reports it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TickRow {
    pub tick: u64,
    pub total_us: u64,
    pub sim_us: u64,
    pub late_us: u64,
    pub orders: u64,
    pub units: u64,
    pub missed: bool,
    pub phases_us: [u64; 3],
    /// Route planning inside `advance` (the planning probe), microseconds.
    pub planning_us: u64,
}

impl TickRow {
    pub(super) fn from_json(value: &Value) -> Option<Self> {
        let field = |index: usize| value.get(index)?.as_u64();
        Some(Self {
            tick: field(0)?,
            total_us: field(1)?,
            sim_us: field(2)?,
            late_us: field(3)?,
            orders: field(4)?,
            units: field(5)?,
            missed: field(6)? != 0,
            phases_us: [
                value.get(8)?.get("orders")?.as_u64()?,
                value.get(8)?.get("combat")?.as_u64()?,
                value.get(8)?.get("hierarchy")?.as_u64()?,
            ],
            planning_us: field(7).unwrap_or(0),
        })
    }

    fn total_ms(&self) -> f64 {
        self.total_us as f64 / 1000.0
    }

    fn sim_ms(&self) -> f64 {
        self.sim_us as f64 / 1000.0
    }

    /// Order application, per-session views and queueing: everything but `advance`.
    fn fan_out_ms(&self) -> f64 {
        self.total_us.saturating_sub(self.sim_us) as f64 / 1000.0
    }
}

/// One periodic sample of the machine side of the run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Sample {
    pub seconds: f64,
    pub tick: u64,
    pub units: u64,
    pub server_cpu_cores: f64,
    pub server_rss_mib: u64,
}

fn series(rows: &[TickRow], pick: impl Fn(&TickRow) -> f64) -> Value {
    Series(rows.iter().map(pick).collect()).summary()
}

/// Tick timings of a window of rows from a server stepping at `tick_hz`.
pub(super) fn window(rows: &[TickRow], wall_seconds: f64, tick_hz: f64) -> Value {
    let missed = rows.iter().filter(|row| row.missed).count();
    let budget_ms = 1_000.0 / tick_hz.max(1.0);
    let over_budget = rows.iter().filter(|row| row.total_ms() > budget_ms).count();
    let orders: u64 = rows.iter().map(|row| row.orders).sum();
    let ticks_per_second = if wall_seconds > 0.0 {
        rows.len() as f64 / wall_seconds
    } else {
        0.0
    };
    json!({
        "ticks": rows.len(),
        "tick_ms": series(rows, TickRow::total_ms),
        "advance_ms": series(rows, TickRow::sim_ms),
        "fan_out_and_orders_ms": series(rows, TickRow::fan_out_ms),
        "phases_ms": {
            "orders": series(rows, |row| row.phases_us[0] as f64 / 1000.0),
            "combat": series(rows, |row| row.phases_us[1] as f64 / 1000.0),
            "hierarchy": series(rows, |row| row.phases_us[2] as f64 / 1000.0),
        },
        "late_start_ms": series(rows, |row| row.late_us as f64 / 1000.0),
        "missed_ticks": missed,
        "missed_tick_rate": round(missed as f64 / rows.len().max(1) as f64),
        "tick_hz": tick_hz,
        "over_budget": over_budget,
        "ticks_per_second": round(ticks_per_second),
        "realtime_factor": round(ticks_per_second / tick_hz.max(1.0)),
        "orders_applied": orders,
        "orders_per_second": round(if wall_seconds > 0.0 { orders as f64 / wall_seconds } else { 0.0 }),
        "units_first": rows.first().map_or(0, |row| row.units),
        "units_last": rows.last().map_or(0, |row| row.units),
        "units_max": rows.iter().map(|row| row.units).max().unwrap_or(0),
    })
}

/// Tick rows grouped at their observed wall-clock minute boundaries.
pub(super) struct Minutes {
    pub windows: Vec<Value>,
    rows: usize,
    seconds: f64,
    tick_hz: f64,
}

impl Minutes {
    pub fn at(tick_hz: u32) -> Self {
        Self {
            windows: Vec::new(),
            rows: 0,
            seconds: 0.0,
            tick_hz: f64::from(tick_hz),
        }
    }

    pub fn record(&mut self, rows: &[TickRow], seconds: f64) {
        if seconds - self.seconds <= 0.01 {
            return;
        }
        let mut value = window(&rows[self.rows..], seconds - self.seconds, self.tick_hz);
        value["minute"] = json!(self.windows.len() + 1);
        value["start_seconds"] = json!(round(self.seconds));
        value["end_seconds"] = json!(round(seconds));
        self.windows.push(value);
        self.rows = rows.len();
        self.seconds = seconds;
    }
}

pub(super) fn timeline(samples: &[Sample]) -> Vec<Value> {
    samples
        .iter()
        .map(|s| {
            json!({
                "t_s": round(s.seconds),
                "tick": s.tick,
                "units": s.units,
                "server_cpu_cores": round(s.server_cpu_cores),
                "server_rss_mib": s.server_rss_mib,
            })
        })
        .collect()
}

/// Route planning's share of the tick and of `advance`, per wall minute.
pub(super) fn planning(rows: &[TickRow], wall_seconds: f64) -> Value {
    let per = (rows.len() as f64 / (wall_seconds / 60.0).max(1.0))
        .ceil()
        .max(1.0) as usize;
    rows.chunks(per)
        .map(|chunk| {
            let total: u64 = chunk.iter().map(|r| r.total_us).sum();
            let sim: u64 = chunk.iter().map(|r| r.sim_us).sum();
            let planning: u64 = chunk.iter().map(|r| r.planning_us).sum();
            json!({
                "first_tick": chunk.first().map(|r| r.tick),
                "ticks": chunk.len(),
                "planning_ms_mean": round(planning as f64 / chunk.len() as f64 / 1000.0),
                "share_of_tick": round(planning as f64 / total.max(1) as f64),
                "share_of_advance": round(planning as f64 / sim.max(1) as f64),
            })
        })
        .collect()
}

/// The server's rolling phase p50/p95 (`GET /admin/perf`, ms), as the
/// owner's live sampler recorded them, for comparison with a real match.
pub(super) fn phase_minute(perf: Option<Value>, routes: Option<Value>, seconds: f64) -> Value {
    let Some(perf) = perf else {
        return json!({"seconds": seconds, "error": "no /admin/perf"});
    };
    let mut row = json!({"seconds": crate::perf_scale::stats::round(seconds),
        "tick_rate": perf["tick_rate"], "missed_ticks": perf["missed_ticks"],
        "missed_total": perf["missed_total"], "units": perf["gameplay_memory"]["units"],
        "rust_ai": perf["rust_ai"]});
    for (name, phase) in perf["phases"].as_object().into_iter().flatten() {
        let ms = |key: &str| {
            phase[key]
                .as_f64()
                .map(|us| crate::perf_scale::stats::round(us / 1000.0))
        };
        row[name] = json!([ms("p50_us"), ms("p95_us")]);
    }
    if let Some(r) = routes {
        // The scheduler's queue now, and its cumulative expiries, for deltas between samples.
        let a = &r["attribution"];
        row["routes"] = json!({
            "waiting": r["waiting"], "waiting_without_planner": r["waiting_without_planner"],
            "planners": r["planners"], "searches": r["searches"],
            "oldest_wait_ticks": r["oldest_wait_ticks"],
            "most_waiting": r["most_waiting"], "most_waiting_player": r["most_waiting_player"],
            "expired": r["expired"],
            "single_expired": a["single_expired"], "group_orders_expired": a["group_orders_expired"],
            "group_members_expired": a["group_members_expired"],
            "queue": r["queue"],
            "order_demand": r["order_demand"],
            "units": r["units"], "movers": r["movers"],
            // Cumulative whole-population passes {calls, visited}, for deltas
            // between samples; later phases gate them at 0 per tick.
            "passes": r["passes"],
        });
    }
    row
}

pub(super) fn mean_max(values: impl Iterator<Item = f64>) -> (f64, f64) {
    let all: Vec<f64> = values.collect();
    let mean = all.iter().sum::<f64>() / all.len().max(1) as f64;
    (
        crate::perf_scale::stats::round(mean),
        crate::perf_scale::stats::round(all.iter().copied().fold(0.0, f64::max)),
    )
}
