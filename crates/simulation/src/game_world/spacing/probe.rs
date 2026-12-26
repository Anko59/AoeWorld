//! Probe, never to be merged: how often a standing unit that found no place tries again in vain.
use super::{GameWorld, PUSH, Separation};
use aoe_core::TileCoord;
use std::{
    cell::Cell,
    collections::HashMap,
    hash::{Hash, Hasher},
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

thread_local! { pub(super) static STEPS: Cell<u64> = const { Cell::new(0) }; }

/// Columns: visits, small steps, nanoseconds. Rows: no part, still, stepped, blocked for the
/// first time or after a change, blocked again with nothing changed, partly seen stacks.
static SUMS: [[AtomicU64; 3]; 6] = [const { [const { AtomicU64::new(0) }; 3] }; 6];
/// Nanoseconds of the probe itself; same surroundings but another answer; phase nanoseconds.
static OWN: AtomicU64 = AtomicU64::new(0);
static WRONG: AtomicU64 = AtomicU64::new(0);
static PHASES: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static LAST: LazyLock<Mutex<HashMap<u32, (u64, u64)>>> = LazyLock::new(Mutex::default);

fn mixed(value: impl Hash) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

impl GameWorld {
    /// Everything the answer of a standing unit depends on, and whether a tile is too full to read.
    fn spacing_signature(&self, index: usize) -> (u64, bool) {
        let unit = self.units[index].state;
        let salt = self.tick.0.wrapping_add(u64::from(unit.id.0));
        let mut sum = mixed((unit.position.x, unit.position.y, unit.task as u32));
        let overfull = self.probe_bodies(index, 4 * PUSH as i32, salt, |id, x, y, kept| {
            sum = sum.wrapping_add(mixed((1_u8, id, x, y, kept)));
        });
        let tile = unit.position.tile_floor();
        for id in self.idle_spacing.nearby(tile, salt).0 {
            if id >= unit.id {
                continue;
            }
            let Some(&other) = self.lookup.get(&id) else { continue };
            let other = &self.units[other];
            let at = other.state.position;
            sum = sum.wrapping_add(mixed((2_u8, id.0, at.x, at.y, other.state.hp == 0, other.order.is_some())));
        }
        for y in tile.y - 2..=tile.y + 2 {
            for x in tile.x - 2..=tile.x + 2 {
                let at = TileCoord::new(x, y);
                let open = self.unit_tile_passable(unit.kind, at, &|| false).unwrap_or(false);
                sum = sum.wrapping_add(mixed((3_u8, x, y, open, self.economy.blocked_tiles.contains(&at))));
            }
        }
        (sum, overfull)
    }

    pub(super) fn probed_spacing_turn(&self, index: usize) -> Option<(Separation, bool)> {
        STEPS.with(|n| n.set(0));
        let begun = Instant::now();
        let turn = self.spacing_turn(index);
        let spent = begun.elapsed();
        let own = Instant::now();
        let steps = STEPS.with(Cell::get);
        let id = self.units[index].state.id.0;
        let row = match &turn {
            None => 0,
            Some((decision, complete)) => {
                let working = self.units[index].state.task == crate::UnitTask::Gathering;
                let (signature, overfull) = if working { (0, false) } else { self.spacing_signature(index) };
                let mut last = LAST.lock().unwrap();
                let same = !working && last.get(&id) == Some(&(self.tick.0.wrapping_sub(4), signature));
                if *decision == Separation::Blocked {
                    last.insert(id, (self.tick.0, signature));
                } else {
                    last.remove(&id);
                }
                let stack = !complete || overfull;
                if same && !stack && *decision != Separation::Blocked {
                    WRONG.fetch_add(1, Relaxed);
                }
                match decision {
                    _ if stack => 5,
                    Separation::Still => 1,
                    Separation::Step(..) => 2,
                    Separation::Blocked if same => 4,
                    Separation::Blocked => 3,
                }
            }
        };
        for (sum, value) in SUMS[row].iter().zip([1, steps, spent.as_nanos() as u64]) {
            sum.fetch_add(value, Relaxed);
        }
        OWN.fetch_add(own.elapsed().as_nanos() as u64, Relaxed);
        turn
    }

    pub(crate) fn spacing_probe(&self, phases: [Duration; 4]) {
        for (sum, spent) in PHASES.iter().zip(phases) {
            sum.fetch_add(spent.as_nanos() as u64, Relaxed);
        }
        if (self.tick.0 + 1) % 100 != 0 {
            return;
        }
        let rows = SUMS.each_ref().map(|row| row.each_ref().map(|n| n.swap(0, Relaxed)));
        let phases = PHASES.each_ref().map(|n| n.swap(0, Relaxed));
        let blocked_now = {
            let mut last = LAST.lock().unwrap();
            last.retain(|_, (tick, _)| *tick + 4 > self.tick.0);
            last.len()
        };
        let idle = self.units.iter().filter(|u| u.state.hp > 0 && u.order.is_none() && u.formation.is_none()).count();
        eprintln!(
            "spacing-probe {{\"tick\":{},\"units\":{},\"idle\":{idle},\"blocked_now\":{blocked_now},\"rows\":{rows:?},\"phases\":{phases:?},\"own\":{},\"wrong\":{}}}",
            self.tick.0 + 1, self.units.len(), OWN.swap(0, Relaxed), WRONG.swap(0, Relaxed)
        );
    }
}
