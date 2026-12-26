//! One agenda of wakes (#1524 W1). A unit or group nothing touches is not
//! visited: work comes from an active list or from here. Each entry is due at
//! a tick, in a phase, for a key (a unit, or a group's leader). The deadline
//! table is authoritative. Each bucket needs only the key. Cancellation
//! clears its deadline, and the first bucket that finds it due consumes it.
//! Ticks within `WHEEL` of the phase's next drain sit in a ring of buckets.
//! Later ones wait in an ordered overflow. A drain returns its keys in id
//! order, so the same build wakes the same keys at any worker count.
//!
//! Derived state, never hashed or saved: a restore reissues every order, and
//! whatever schedules a key schedules it again then.
use aoe_core::EntityId;
use std::collections::BTreeMap;

#[cfg(test)]
mod oracle;
#[cfg(test)]
mod tests;

/// Ticks held in the ring; 25.6 s at 10 Hz.
const WHEEL: u64 = 256;

/// What a wake is for. Phases drain separately, each at its own point in the
/// tick.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(usize)]
pub(crate) enum Phase {
    /// A lone mover asleep until its next turn: it rejoins the movers.
    Mover,
    /// An unwatched group dozing until its next turn (a ride's placement or
    /// a stride's step): it rejoins the active groups.
    Group,
    /// Never scheduled: counts the group members steered (proposed a step).
    Member,
    /// A trade unit between looks at its route: walking a leg or waiting for
    /// a partner.
    Trade,
}
const PHASES: usize = 4;

#[derive(Debug, Default)]
struct Wheel {
    /// `ring[t % WHEEL]` holds the entries due at tick `t`, for
    /// `next <= t < next + WHEEL`.
    ring: Vec<Vec<EntityId>>,
    overflow: BTreeMap<u64, Vec<EntityId>>,
    /// The next tick to drain.
    next: u64,
    /// By key: the tick its live entry is due, `u64::MAX` when none.
    due: Vec<u64>,
    pending: usize,
    /// Keys the phase visited since the world began, woken or active.
    visited: u64,
}

impl Wheel {
    /// A drain takes every bucket through `tick` before returning, with
    /// no intervening edits. An older copy may consume a new deadline
    /// only when both fall in this drain. All later copies then see MAX.
    fn wake(&mut self, key: EntityId, tick: u64, out: &mut Vec<EntityId>) {
        let due = &mut self.due[key.0 as usize];
        if *due != u64::MAX && *due <= tick {
            *due = u64::MAX;
            self.pending -= 1;
            out.push(key);
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Agenda {
    wheels: [Wheel; PHASES],
}

impl Agenda {
    /// Wakes `key` in `phase` at `tick` (or at the phase's next drain if that
    /// is later), replacing any wake it had in that phase.
    pub(crate) fn schedule(&mut self, phase: Phase, key: EntityId, tick: u64) {
        let wheel = &mut self.wheels[phase as usize];
        if wheel.ring.is_empty() {
            wheel.ring = (0..WHEEL).map(|_| Vec::new()).collect();
        }
        let at = key.0 as usize;
        if at >= wheel.due.len() {
            wheel.due.resize(at + 1, u64::MAX);
        }
        let tick = tick.max(wheel.next);
        if wheel.due[at] == tick {
            return;
        }
        if wheel.due[at] == u64::MAX {
            wheel.pending += 1;
        }
        wheel.due[at] = tick;
        if tick < wheel.next + WHEEL {
            wheel.ring[(tick % WHEEL) as usize].push(key);
        } else {
            wheel.overflow.entry(tick).or_default().push(key);
        }
    }

    /// Drops `key`'s wake in `phase`, if it has one.
    pub(crate) fn cancel(&mut self, phase: Phase, key: EntityId) {
        let wheel = &mut self.wheels[phase as usize];
        let at = key.0 as usize;
        if wheel.due.get(at).is_some_and(|&due| due != u64::MAX) {
            wheel.due[at] = u64::MAX;
            wheel.pending -= 1;
        }
    }

    /// The tick `key` wakes in `phase`, if it is asleep there.
    pub(crate) fn due(&self, phase: Phase, key: EntityId) -> Option<u64> {
        let wheel = &self.wheels[phase as usize];
        wheel
            .due
            .get(key.0 as usize)
            .copied()
            .filter(|&due| due != u64::MAX)
    }

    /// Appends, in id order, the keys whose wake in `phase` falls due by
    /// `tick`. True when any did.
    pub(crate) fn drain(&mut self, phase: Phase, tick: u64, out: &mut Vec<EntityId>) -> bool {
        let wheel = &mut self.wheels[phase as usize];
        if wheel.ring.is_empty() || tick < wheel.next {
            wheel.next = wheel.next.max(tick + 1);
            return false;
        }
        let start = out.len();
        if tick - wheel.next >= WHEEL {
            // Behind by a whole ring (a first drain, after a restore): all of
            // it is due, and so is the overflow up to `tick`.
            let late = wheel.overflow.split_off(&(tick + 1));
            let due = std::mem::replace(&mut wheel.overflow, late);
            let ring = wheel.ring.iter_mut().flat_map(std::mem::take);
            let entries: Vec<_> = ring.chain(due.into_values().flatten()).collect();
            for entry in entries {
                wheel.wake(entry, tick, out);
            }
            wheel.next = tick + 1;
            for later in wheel.next..wheel.next + WHEEL {
                if let Some(entries) = wheel.overflow.remove(&later) {
                    wheel.ring[(later % WHEEL) as usize].extend(entries);
                }
            }
        } else {
            while wheel.next <= tick {
                let now = wheel.next;
                let bucket = std::mem::take(&mut wheel.ring[(now % WHEEL) as usize]);
                for entry in bucket {
                    wheel.wake(entry, tick, out);
                }
                wheel.next += 1;
                // An overflow entry that now fits the ring moves into it.
                let horizon = wheel.next + WHEEL - 1;
                if let Some(entries) = wheel.overflow.remove(&horizon) {
                    wheel.ring[(horizon % WHEEL) as usize].extend(entries);
                }
            }
        }
        out[start..].sort_unstable();
        out.len() > start
    }

    pub(crate) fn storage_bytes(&self) -> usize {
        use super::changes::memory::{tree, vector};
        self.wheels
            .iter()
            .map(|wheel| {
                vector(&wheel.due)
                    + vector(&wheel.ring)
                    + tree(&wheel.overflow)
                    + wheel
                        .ring
                        .iter()
                        .chain(wheel.overflow.values())
                        .map(vector)
                        .sum::<usize>()
            })
            .sum()
    }

    /// Keys asleep in `phase`.
    pub(crate) fn pending(&self, phase: Phase) -> usize {
        self.wheels[phase as usize].pending
    }

    /// Counts `count` keys the phase visited this tick: what a unit nothing
    /// touches must stop costing (the W1 row).
    pub(crate) fn visit(&mut self, phase: Phase, count: usize) {
        self.wheels[phase as usize].visited += count as u64;
    }

    /// Keys `phase` visited since the world began.
    pub(crate) fn visited(&self, phase: Phase) -> u64 {
        self.wheels[phase as usize].visited
    }
}
