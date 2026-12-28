//! Applied-command recording and headless replay. Files are local benchmark inputs.
use super::{GameplayService, PendingAction, commands};
use aoe_core::PlayerId;
use aoe_simulation::TickPhase;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
    path::Path,
    sync::Arc,
};
pub(crate) mod counter;
mod game;
mod moment;
pub(crate) mod notes;
pub(crate) mod playback;
mod timing;
pub use counter::ThreadInstructions;
pub use game::{Marks, RecordTo};
pub(crate) use game::{save_before, save_name};
pub use timing::Timing;

/// Whether this host gives the replay a hardware instruction counter; `Err` says why not. Without
/// one a replay can still play and time its ticks (`ReplayCounting::Uncounted`).
pub fn instruction_counter() -> std::result::Result<(), String> {
    counter::pinned()
        .map(drop)
        .map_err(|error| error.to_string())
}

/// How a replay counts instructions: with the hardware counter, which must open on every tick
/// (any failure stops the replay), or not at all, every count zero.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReplayCounting {
    Hardware,
    Uncounted,
}
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Clone, Serialize, Deserialize)]
pub struct RecordedCommand {
    pub player: PlayerId,
    action: PendingAction,
}
#[derive(Serialize, Deserialize)]
pub struct RecordedTick {
    /// Tick BEFORE application; commands retain their actual application order.
    pub tick: u64,
    pub commands: Vec<RecordedCommand>,
    /// The human clients' views this tick ran with (`set_human_views`).
    pub views: Vec<aoe_simulation::HumanView>,
    pub hash: [u8; 32],
}
#[derive(Serialize, Deserialize)]
enum Row {
    Header {
        ticks: usize,
        start_tick: u64,
        /// Simulation steps per second the recorded world ran at: its ticks
        /// count in that rate, and a replay must restore at it.
        tick_hz: u32,
        initial_hash: [u8; 32],
        map_hash: Option<[u8; 32]>,
    },
    Tick(RecordedTick),
    Complete,
}
pub struct Recording {
    pub tick_hz: u32,
    pub initial_hash: [u8; 32],
    pub map_hash: Option<[u8; 32]>,
    pub ticks: Vec<RecordedTick>,
}
impl Recording {
    /// Reject interrupted writes, extra rows, missing ticks and tick gaps.
    pub fn read(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        if file.metadata()?.len() > 1 << 30 {
            return Err("recording exceeds 1 GiB".into());
        }
        let mut rows = BufReader::new(file).lines();
        let Row::Header {
            ticks,
            start_tick,
            tick_hz,
            initial_hash,
            map_hash,
        } = serde_json::from_str(&rows.next().ok_or("missing header")??)?
        else {
            return Err("missing header".into());
        };
        if ticks == 0 || ticks > 1_000_000 {
            return Err("invalid tick count".into());
        }
        let mut result = Self {
            tick_hz,
            initial_hash,
            map_hash,
            ticks: Vec::new(),
        };
        for index in 0..ticks {
            let Row::Tick(tick) =
                serde_json::from_str(&rows.next().ok_or("incomplete recording")??)?
            else {
                return Err("expected tick".into());
            };
            if tick.tick != start_tick + index as u64 {
                return Err("recording has a tick gap".into());
            }
            result.ticks.push(tick);
        }
        if !matches!(
            serde_json::from_str::<Row>(&rows.next().ok_or("incomplete recording")??)?,
            Row::Complete
        ) || rows.next().is_some()
        {
            return Err("missing completion or extra rows".into());
        }
        Ok(result)
    }
}

pub(crate) struct Recorder {
    file: BufWriter<File>,
    remaining: usize,
    waiting_for_ai: bool,
}
impl Recorder {
    fn row(&mut self, row: &Row) -> Result<()> {
        serde_json::to_writer(&mut self.file, row)?;
        self.file.write_all(b"\n")?;
        self.file.flush()?;
        Ok(())
    }
}
impl GameplayService {
    /// Hold the saved state until the ordinary skirmish fleet is connected.
    pub(crate) async fn start_saved_recording(&self, path: &Path, ticks: usize) -> Result<()> {
        self.start_recording(path, ticks).await?;
        self.recording
            .lock()
            .map_err(|_| "recording lock poisoned")?
            .as_mut()
            .ok_or("recording is not armed")?
            .waiting_for_ai = true;
        self.set_paused(true);
        Ok(())
    }
    pub(crate) fn recording_ai_ready(&self) {
        if let Ok(mut guard) = self.recording.lock()
            && let Some(recorder) = guard.as_mut()
            && std::mem::take(&mut recorder.waiting_for_ai)
        {
            self.set_paused(false);
        }
    }
    /// Arm before a restored service becomes visible to the tick clock or AIs.
    pub async fn start_recording(&self, path: &Path, ticks: usize) -> Result<()> {
        if ticks == 0 || ticks > 1_000_000 {
            return Err("invalid recording tick count".into());
        }
        let world = self.world.read().await;
        let mut guard = self
            .recording
            .lock()
            .map_err(|_| "recording lock poisoned")?;
        if guard.is_some() {
            return Err("recording already armed".into());
        }
        let mut recorder = Recorder {
            file: BufWriter::new(File::create_new(path)?),
            remaining: ticks,
            waiting_for_ai: false,
        };
        recorder.row(&Row::Header {
            ticks,
            start_tick: world.tick().0,
            tick_hz: world.config().tick_hz,
            initial_hash: world.canonical_hash(),
            map_hash: self.map_content_hash,
        })?;
        *guard = Some(recorder);
        Ok(())
    }
    pub(super) fn record_inputs(
        &self,
        pending: &[super::tick::IntakeOrder],
    ) -> Option<Vec<RecordedCommand>> {
        let benchmark = self.recording.lock().ok()?;
        let armed = benchmark.as_ref().is_some_and(|r| r.remaining > 0);
        (armed || self.tape.records()).then(|| {
            let record = |order: &super::tick::IntakeOrder| RecordedCommand {
                player: order.player,
                action: order.command.action.clone(),
            };
            pending.iter().map(record).collect()
        })
    }
    pub(super) fn record_finished(
        &self,
        tick: u64,
        commands: Vec<RecordedCommand>,
        world: &aoe_simulation::GameWorld,
    ) -> Result<()> {
        let mut guard = self
            .recording
            .lock()
            .map_err(|_| "recording lock poisoned")?;
        let Some(recorder) = guard.as_mut().filter(|r| r.remaining > 0) else {
            return self.tape.stepped(tick, commands, world);
        };
        recorder.row(&Row::Tick(RecordedTick {
            tick,
            commands,
            views: world.human_views().to_vec(),
            hash: world.canonical_hash(),
        }))?;
        recorder.remaining -= 1;
        if recorder.remaining == 0 {
            recorder.row(&Row::Complete)?;
            recorder.file.get_ref().sync_all()?;
        }
        Ok(())
    }
    /// No sessions, AI execution, transport, sleeps or disk writes. The callback
    /// receives instruction counts and CPU time before canonical hashing and bookkeeping.
    pub async fn replay_step(
        &self,
        tick: &RecordedTick,
        counting: ReplayCounting,
        measured: &mut dyn FnMut(Timing),
    ) -> Result<[u8; 32]> {
        match counting {
            ReplayCounting::Hardware => {
                self.replay_step_using(tick, measured, timing::Probe::open)
                    .await
            }
            ReplayCounting::Uncounted => {
                self.replay_step_using(tick, measured, timing::Probe::uncounted)
                    .await
            }
        }
    }
    async fn replay_step_using(
        &self,
        tick: &RecordedTick,
        measured: &mut dyn FnMut(Timing),
        open: impl FnOnce() -> std::io::Result<timing::Probe>,
    ) -> Result<[u8; 32]> {
        let mut world = self.world.write().await;
        if world.tick().0 != tick.tick {
            return Err("replay tick differs from world".into());
        }
        let probe = Arc::new(open()?);
        if !crate::config::trace_outer_only() {
            world.set_planning_probe(probe.clone());
            if let aoe_simulation::Terrain::Map { generator, .. } = world.terrain() {
                generator.set_navigation_probe(probe.clone());
            }
        }
        // The report's names are built before the counters start and its tables
        // after they stop; inside the measured tick only raw integers are kept.
        let names: Vec<String> = tick
            .commands
            .iter()
            .map(|c| command_name(&c.action))
            .collect();
        world.set_human_views(&tick.views);
        let mut raw = Vec::with_capacity(tick.commands.len());
        let threads = || {
            std::fs::read_dir("/proc/self/task").unwrap().flatten().filter_map(|entry| {
                let stat = std::fs::read_to_string(entry.path().join("schedstat")).ok()?;
                let name = std::fs::read_to_string(entry.path().join("comm")).ok()?;
                let mut fields = stat.split_whitespace();
                Some((entry.file_name().to_string_lossy().to_string(), (name.trim().to_owned(), fields.next()?.parse::<u64>().ok()?, fields.next()?.parse::<u64>().ok()?)))
            }).collect::<std::collections::BTreeMap<_,_>>()
        };
        let stamp = |name: &'static str| {
            use nix::time::{ClockId, clock_gettime};
            let ns = |id| {
                let t = clock_gettime(id).unwrap();
                t.tv_sec() as u64 * 1_000_000_000 + t.tv_nsec() as u64
            };
            (name, ns(ClockId::CLOCK_MONOTONIC), ns(ClockId::CLOCK_PROCESS_CPUTIME_ID), timing::cpu().unwrap())
        };
        let before = threads();
        let mut stamps = Vec::with_capacity(14);
        stamps.push(stamp("begin"));
        let wall = std::time::Instant::now();
        let started = probe.sample()?;
        let meter = timing::ParallelMeter::install(probe.clone());
        let parallel_before = aoe_simulation::parallel_meter::inside_total();
        let prepare_started = probe.sample()?;
        let mut prepared = commands::prepare_batch(
            &world,
            tick.commands
                .iter()
                .map(|command| (command.player, &command.action)),
        );
        probe.record("order_prepare", probe.sample()? - prepare_started);
        for command in &tick.commands {
            let prepared = prepared.next().flatten();
            let issuer = if self
                .slots
                .iter()
                .any(|s| s.player == command.player && s.human)
            {
                aoe_simulation::OrderIssuer::Player
            } else {
                aoe_simulation::OrderIssuer::PythonAi
            };
            let before = probe.read()?;
            let result = world.with_order_issuer(issuer, |w| {
                w.record_order_decisions(command.action.decision_count());
                commands::apply_prepared(w, command.player, command.action.clone(), prepared)
            });
            raw.push((issuer, result, probe.read()?.saturating_sub(before)));
        }
        probe.record("orders", probe.sample()? - started);
        let mut last = probe.sample()?;
        let mut last_parallel = aoe_simulation::parallel_meter::inside_total();
        probe.record_parallel("orders", last_parallel - parallel_before);
        stamps.push(stamp("orders"));
        world.advance_with_probe(
            &mut |_| true,
            &mut |phase: TickPhase| match probe.sample() {
                Ok(now) => {
                    stamps.push(stamp(timing::phase_name(phase)));
                    probe.record(timing::phase_name(phase), now - last);
                    let inside = aoe_simulation::parallel_meter::inside_total();
                    probe.record_parallel(timing::phase_name(phase), inside - last_parallel);
                    last_parallel = inside;
                    last = now;
                }
                Err(_) => probe.fail(),
            },
        );
        let total = probe.sample()? - started;
        let wall_ns = u64::try_from(wall.elapsed().as_nanos()).unwrap_or(u64::MAX);
        stamps.push(stamp("finish"));
        let after = threads();
        eprintln!("TRACE {}", serde_json::json!([tick.tick, stamps, before, after]));
        drop(meter);
        probe.finish()?;
        let (commands, refused) = attribute_commands(tick, &names, &raw);
        let (phases_instructions, phases_cpu_ns) = probe.drain();
        measured(Timing {
            instructions: total.instructions,
            cpu_ns: total.cpu_ns,
            wall_ns,
            phases_instructions,
            phases_parallel_instructions: probe.drain_parallel(),
            parallel_sites: aoe_simulation::parallel_meter::drain(),
            phases_cpu_ns,
            navigation_calls: probe.navigation_calls(),
            commands,
            refused,
        });
        let hash = world.canonical_hash();
        world.take_resource_changes();
        world.take_remembered_building_changes();
        Ok(hash)
    }
}

#[cfg(test)]
mod tests;

fn command_name(action: &PendingAction) -> String {
    match serde_json::to_value(action) {
        Ok(serde_json::Value::Object(o)) => o.keys().next().cloned().unwrap_or_default(),
        Ok(serde_json::Value::String(s)) => s,
        _ => String::new(),
    }
}

type Raw = (
    aoe_simulation::OrderIssuer,
    aoe_protocol::CommandResult,
    u64,
);
type Attribution = (
    BTreeMap<String, (u64, u64)>,
    Vec<(u64, u16, String, String, u64)>,
);

/// Per-command instructions keyed `issuer:kind:Result`, plus every refused command's
/// action. Runs after the counters stop, so none of its work is in a tick's total.
fn attribute_commands(tick: &RecordedTick, names: &[String], raw: &[Raw]) -> Attribution {
    let mut table = BTreeMap::<String, (u64, u64)>::new();
    let mut refused = Vec::new();
    for ((command, name), (issuer, result, spent)) in tick.commands.iter().zip(names).zip(raw) {
        let who = if *issuer == aoe_simulation::OrderIssuer::Player {
            "player"
        } else {
            "python_ai"
        };
        let key = format!("{who}:{name}:{result:?}");
        let row = table.entry(key.clone()).or_default();
        row.0 += 1;
        row.1 += spent;
        if *result != aoe_protocol::CommandResult::Accepted {
            let action = serde_json::to_string(&command.action).unwrap_or_default();
            refused.push((tick.tick, command.player.0, key, action, *spent));
        }
    }
    (table, refused)
}
