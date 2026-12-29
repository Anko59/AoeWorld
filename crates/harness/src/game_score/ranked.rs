//! A ranked game is a single window, from the first order to the last tick.
//! Keep timings outside the league's deterministic result and only export
//! registered numbers. The raw report can include diagnostic source locations.
use super::{
    BoxError,
    counters::Recorder,
    pr::numbers,
    scenarios::Span,
    windows::{self, Record, TICKS_PER_MINUTE},
};
use aoe_core::PlayerId;
use aoe_server::HeadlessMatch;
use aoe_simulation::GameWorld;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

pub(crate) struct Monitor {
    seat: u16,
    field: Recorder,
    reference: Recorder,
    overhead: Duration,
    scenes: Vec<aoe_simulation::StageList>,
}

impl Monitor {
    pub(crate) fn start(world: &GameWorld, seats: usize, seat: u16) -> Self {
        let start = Instant::now();
        let recorder = || Recorder::new(seats, world.config().tick_hz);
        let mut field = recorder();
        let mut reference = recorder().for_realm(PlayerId(seat));
        if let Some(ground) = super::choke::MapGround::of(world) {
            field.watch_necks(&super::choke::neck_lines(&ground));
        }
        field.start(world);
        reference.start(world);
        Self {
            seat,
            field,
            reference,
            overhead: start.elapsed(),
            scenes: Vec::new(),
        }
    }

    pub(crate) fn tick(&mut self, world: &GameWorld, spent: Duration) {
        let start = Instant::now();
        for recorder in [&mut self.field, &mut self.reference] {
            recorder.tick(world, spent);
            if world.tick().0.is_multiple_of(TICKS_PER_MINUTE) {
                recorder.sample(world, 0);
            }
        }
        if matches!(world.tick().0, 6_000 | 18_000 | 30_000) {
            self.scenes.push(world.stage_list());
        }
        self.overhead += start.elapsed();
    }

    pub(crate) async fn finish(mut self, game: &HeadlessMatch) -> Result<Value, BoxError> {
        let start = Instant::now();
        let ticks = self.field.rows.len() as u64;
        if !ticks.is_multiple_of(TICKS_PER_MINUTE) {
            game.gameplay()
                .inspect_scale_world(|world| {
                    self.field.sample(world, 0);
                    self.reference.sample(world, 0);
                })
                .await;
        }
        // Drain the phases once. A headless game has no viewer.
        game.take_viewer_micros();
        let phases = game.take_phase_totals();
        let commands = game.event_commands().await;
        let rows = report(&self.field, None, commands.as_ref())?;
        let reference = report(&self.reference, Some(self.seat), commands.as_ref())?;
        Ok(json!({
            "ticks": ticks, "rows": rows, "reference": reference,
            "phase_us": phases, "scenes": self.scenes,
            "observer_seconds": (self.overhead + start.elapsed()).as_secs_f64(),
        }))
    }
}

fn report(
    recorder: &Recorder,
    seat: Option<u16>,
    commands: Option<&BTreeMap<(u16, &'static str), u64>>,
) -> Result<BTreeMap<&'static str, Value>, BoxError> {
    let record = Record {
        rows: &recorder.rows,
        samples: &recorder.samples,
        events: &recorder.events,
    };
    let span = Span {
        id: "ranked",
        from: 0,
        to: record.rows.len() as u64,
    };
    let mut window = windows::window(record, &span)?;
    if let Some(counts) = commands {
        window.service.ai_commands =
            windows::commands::totals(counts.iter().filter_map(|(&(who, kind), &n)| {
                seat.is_none_or(|id| id == who).then_some((kind, n))
            }));
    }
    let window = serde_json::to_value(window)?;
    let mut rows = BTreeMap::new();
    for (path, _) in numbers::labels() {
        // Only the built-in AI can report why it launched an attack.
        if path == "fights.counter_attacks"
            || path.starts_with("cost.viewer_ms.")
            || (seat.is_some() && !attributable(path))
        {
            continue;
        }
        let root = if path.starts_with("cost.") || path.starts_with("efficiency.") {
            &window
        } else {
            &window["service"]
        };
        let value = path.split('.').fold(root, |value, key| &value[key]);
        if value.is_number() {
            rows.insert(path, value.clone());
        }
    }
    Ok(rows)
}

fn attributable(path: &str) -> bool {
    path.starts_with("counters.buildings_begun_")
        || path.starts_with("ai_commands.")
        || path.starts_with("arrival.")
        || path.starts_with("turn_backs.")
        || matches!(
            path,
            "size.units"
                | "size.villagers"
                | "size.idle_villagers_permille"
                | "size.villagers_shut_in"
                | "size.buildings"
                | "size.buildings_produced"
                | "size.completed_town_centers"
                | "size.units_produced"
                | "size.technologies_researched"
                | "size.ages_advanced"
                | "fights.kills"
                | "fights.losses"
        )
}
