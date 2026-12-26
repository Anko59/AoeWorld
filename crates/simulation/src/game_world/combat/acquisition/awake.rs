//! Two bits per entity, one per cadence. Select a whole word of seekers
//! at once, even at a non-reference rate such as 10 Hz. A seeker moves
//! between active and idle in constant time. No per-tick sort.
use crate::game_world::IdSet;
#[cfg(test)]
use crate::game_world::{IdList, IdTree};
use aoe_core::EntityId;

/// Reference ticks between two looks of an active seeker.
pub(crate) const ACTIVE_TICKS: u64 = 4;
/// Reference ticks between two looks of an idle one: a second.
pub(crate) const IDLE_TICKS: u64 = 20;

#[derive(Debug, Default)]
pub(crate) struct Awake {
    active: IdSet,
    /// The formation already owns these looks. Check the duty again
    /// every two seconds, staggered by id, and on leaving the group.
    pub(super) delegated: super::marks::Marks,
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
    pub(super) fn storage_bytes(&self) -> usize {
        self.active.storage_bytes()
            + self.idle.storage_bytes()
            + self.delegated.storage_bytes()
            + self.stirred.storage_bytes()
    }

    /// Joins as idle: a newcomer (a spawn, a woken sleeper) is idle until
    /// an event says otherwise, and that event activates it.
    pub(crate) fn insert(&mut self, id: EntityId) {
        if !self.active.contains(id) {
            self.idle.insert(id);
            self.stirred.insert(id);
        }
    }

    pub(crate) fn remove(&mut self, id: &EntityId) {
        self.delegated.remove(*id);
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
    pub(crate) fn idle_set(&self) -> IdList {
        self.idle.iter().collect()
    }

    #[cfg(test)]
    pub(crate) fn set(&self) -> IdTree {
        self.active.union(&self.idle).collect()
    }

    /// Exactly the ids where (tick + id) is divisible by the current
    /// cadence, including after a rate change.
    pub(crate) fn turn(&self, tick: u64, period: u64) -> Vec<EntityId> {
        self.unescorted_turn(tick, period, &super::marks::Marks::default())
            .0
    }

    /// Sentries already monitor the sleeping column's whole footprint.
    /// Ignore only its members, not other soldiers on the same roster page.
    pub(crate) fn unescorted_turn(
        &self,
        tick: u64,
        period: u64,
        covered: &super::marks::Marks,
    ) -> (Vec<EntityId>, u64) {
        let saved = std::cell::Cell::new(0u64);
        let period = period.max(1);
        let active = turn_mask(tick, period);
        let idle_period = period * (IDLE_TICKS / ACTIVE_TICKS);
        let idle = turn_mask(tick, idle_period);
        let review = turn_mask(tick, 2 * idle_period);
        let capacity = self.active.len() / period as usize + self.idle.len() / idle_period as usize;
        let mut out = Vec::with_capacity(capacity + 64);
        out.extend(self.active.union_masked(&self.idle, |start, a, b| {
            let due = (a & active(start)) | (b & idle(start));
            let due = due & (!self.delegated.word(start) | review(start));
            let patrolled = covered.word(start);
            saved.set(saved.get() + u64::from((patrolled & due).count_ones()));
            due & !patrolled
        }));
        (out, saved.get())
    }
}

#[cfg(test)]
#[path = "turn_tests.rs"]
mod tests;
