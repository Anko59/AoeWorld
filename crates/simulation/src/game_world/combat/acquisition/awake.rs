//! Two bits per entity, one per cadence. Select a whole word of seekers
//! at once, even at a non-reference rate such as 10 Hz. A seeker moves
//! between active and idle in constant time. No per-tick sort.
use crate::game_world::IdSet;
use aoe_core::EntityId;
#[cfg(test)]
use std::collections::BTreeSet;

/// Reference ticks between two looks of an active seeker.
pub(crate) const ACTIVE_TICKS: u64 = 4;
/// Reference ticks between two looks of an idle one: a second.
pub(crate) const IDLE_TICKS: u64 = 20;

#[derive(Debug, Default)]
pub(crate) struct Awake {
    active: IdSet,
    idle: IdSet,
    /// Every id that may be idle here, asleep or parked (`Quiet`): a wake
    /// of any other id changes nothing (`marks.rs`).
    pub(super) stirred: super::marks::Marks,
}

/// Bits at offsets 0, period, ... in a word. Shift by the first
/// due id relative to this word, handling periods wider than a word.
fn turn_mask(tick: u64, period: u64) -> impl Fn(usize) -> u64 {
    let pattern = (0..64)
        .step_by(period.min(64) as usize)
        .fold(0u64, |bits, i| bits | (1 << i));
    let phase = tick % period;
    move |start| {
        let residue = (phase + start as u64) % period;
        let shift = if residue == 0 { 0 } else { period - residue };
        if shift < 64 { pattern << shift } else { 0 }
    }
}

impl Awake {
    /// Joins as idle: a newcomer (a spawn, a woken sleeper) is idle until
    /// an event says otherwise, and that event activates it.
    pub(crate) fn insert(&mut self, id: EntityId) {
        if !self.active.contains(id) {
            self.idle.insert(id);
            self.stirred.insert(id);
        }
    }

    pub(crate) fn remove(&mut self, id: &EntityId) {
        if !self.idle.remove(*id) {
            self.active.remove(*id);
        }
    }

    /// An idle seeker becomes active again (no-op otherwise).
    #[inline]
    pub(crate) fn activate(&mut self, id: EntityId) {
        if self.idle.remove(id) {
            self.active.insert(id);
        }
    }

    /// An active seeker found standing idle looks once a second from now on.
    pub(crate) fn idle(&mut self, id: EntityId) {
        if self.active.remove(id) {
            self.idle.insert(id);
            self.stirred.insert(id);
        }
    }

    pub(crate) fn contains(&self, id: &EntityId) -> bool {
        self.idle.contains(*id) || self.active.contains(*id)
    }

    pub(crate) fn extend(&mut self, ids: impl IntoIterator<Item = EntityId>) {
        for id in ids {
            self.insert(id);
        }
    }

    #[cfg(test)]
    pub(crate) fn is_active(&self, id: EntityId) -> bool {
        self.active.contains(id)
    }

    #[cfg(test)]
    pub(crate) fn idle_set(&self) -> BTreeSet<EntityId> {
        self.idle.iter().collect()
    }

    #[cfg(test)]
    pub(crate) fn set(&self) -> BTreeSet<EntityId> {
        self.active.union(&self.idle).collect()
    }

    /// Exactly the ids where (tick + id) is divisible by the current
    /// cadence, including after a rate change.
    pub(crate) fn turn(&self, tick: u64, period: u64) -> Vec<EntityId> {
        let period = period.max(1);
        let active = turn_mask(tick, period);
        let idle_period = period * (IDLE_TICKS / ACTIVE_TICKS);
        let idle = turn_mask(tick, idle_period);
        let capacity = self.active.len() / period as usize + self.idle.len() / idle_period as usize;
        let mut out = Vec::with_capacity(capacity + 64);
        out.extend(self.active.union_masked(&self.idle, |start, a, b| {
            (a & active(start)) | (b & idle(start))
        }));
        out
    }
}

#[cfg(test)]
#[path = "turn_tests.rs"]
mod tests;
