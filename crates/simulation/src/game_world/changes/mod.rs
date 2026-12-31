//! Sparse mutation journals. Immutable access never marks a unit; mutable
//! access conservatively marks it, including orders between simulation ticks.
pub(crate) mod memory;
use super::{GameWorld, IdMap, IdTree, StoredUnit};
use aoe_core::{EntityId, PlayerId};
use std::collections::BTreeMap;
use std::ops::{Deref, Index, IndexMut};
use std::slice::SliceIndex;

/// Sparse ids with constant-time deduplication. Reset only touched bitmap
/// words, never the population or the entity-id high-water range. The two id
/// vectors trade places at publication so initial spawns need no copying.
#[derive(Debug, Default)]
struct Journal {
    ids: Vec<EntityId>,
    words: Vec<u64>,
    touched_words: Vec<usize>,
    unordered: bool,
}

impl Journal {
    #[inline]
    fn insert(&mut self, id: EntityId) {
        let word = id.0 as usize / 64;
        if word >= self.words.len() {
            self.words.resize(word + 1, 0);
        }
        let bit = 1 << (id.0 % 64);
        let bits = &mut self.words[word];
        if *bits & bit != 0 {
            return;
        }
        if *bits == 0 {
            self.touched_words.push(word);
        }
        *bits |= bit;
        self.unordered |= self.ids.last().is_some_and(|last| *last > id);
        self.ids.push(id);
    }

    fn contains(&self, id: EntityId) -> bool {
        self.words
            .get(id.0 as usize / 64)
            .is_some_and(|word| word & (1 << (id.0 % 64)) != 0)
    }

    fn extend(&mut self, ids: impl IntoIterator<Item = EntityId>) {
        for id in ids {
            self.insert(id);
        }
    }

    fn publish(&mut self, output: &mut Vec<EntityId>) {
        if self.unordered {
            self.ids.sort_unstable();
        }
        std::mem::swap(&mut self.ids, output);
        self.ids.clear();
        self.unordered = false;
        for word in self.touched_words.drain(..) {
            self.words[word] = 0;
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Units {
    #[cfg(not(test))]
    values: Vec<StoredUnit>,
    #[cfg(test)]
    values: super::unit_access::UnitStore,
    dirty: Journal,
    /// Each player's slots keyed by unit id, so one player's technology visits
    /// only that player's units. Kept by push, swap_remove and change_owners.
    // IDs of different realms interleave. A world-sized page table per
    // owner used to allocate a 2 KiB block for even one unit in 4096.
    owned: BTreeMap<PlayerId, BTreeMap<EntityId, u32>>,
}

impl Deref for Units {
    type Target = [StoredUnit];
    fn deref(&self) -> &Self::Target {
        &self.values
    }
}
impl<I: SliceIndex<[StoredUnit]>> Index<I> for Units {
    type Output = I::Output;
    fn index(&self, at: I) -> &Self::Output {
        &self.values[at]
    }
}
impl IndexMut<usize> for Units {
    fn index_mut(&mut self, at: usize) -> &mut StoredUnit {
        let unit = &mut self.values[at];
        self.dirty.insert(unit.state.id);
        unit
    }
}
impl<'a> IntoIterator for &'a Units {
    type Item = &'a StoredUnit;
    type IntoIter = std::slice::Iter<'a, StoredUnit>;
    fn into_iter(self) -> Self::IntoIter {
        self.values.iter()
    }
}
impl<'a> IntoIterator for &'a mut Units {
    type Item = &'a mut StoredUnit;
    type IntoIter = std::slice::IterMut<'a, StoredUnit>;
    fn into_iter(self) -> Self::IntoIter {
        self.mark_all();
        self.values.iter_mut()
    }
}
impl Units {
    /// Slots of `player`'s units whose state `keep` accepts, in id order, read
    /// without reporting any unit: write through `IndexMut`, which reports only
    /// the slots it touches. Visits only that player's units, never the world,
    /// so one technology neither scans nor journals other players (#1524 W1).
    pub(crate) fn matching(
        &self,
        player: PlayerId,
        keep: impl Fn(&crate::GameUnit) -> bool,
    ) -> Vec<usize> {
        self.owned
            .get(&player)
            .into_iter()
            .flat_map(|slots| slots.values().map(|&slot| slot as usize))
            .filter(|&at| keep(&self.values[at].state))
            .collect()
    }
    pub(crate) fn len(&self) -> usize {
        self.values.len()
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
    fn mark_all(&mut self) {
        // The probe counts the caller's exposed slots once, independently of
        // the journal's internal reads of those same slots.
        #[cfg(test)]
        let values = self.values.oracle_slice();
        #[cfg(not(test))]
        let values = &self.values;
        self.dirty.extend(values.iter().map(|u| u.state.id));
    }
    /// Adds movement credit to the unit's order without journaling it: the
    /// carried credit is not part of any published unit state, so a unit
    /// that only banks a skipped step (`bank_rest`) is not republished.
    /// Returns false when the unit has no order.
    pub(crate) fn bank_speed_carry(&mut self, at: usize, credit: u64) -> bool {
        let Some(order) = self.values[at].order.as_mut() else {
            return false;
        };
        order.speed_carry = order.speed_carry.saturating_add(credit);
        true
    }
    /// Mutable access that does not report the unit as changed, for writes
    /// no client sees: its order, route, obstruction and planner. A caller
    /// that may change `state` reports it with `report`. Every applied step
    /// used to report its unit, so the server's frame converted about 21,600
    /// units a tick on R1 to find about 4,400 changed (#978).
    pub(crate) fn unreported(&mut self, at: usize) -> &mut StoredUnit {
        &mut self.values[at]
    }
    /// Reports `id` as changed this tick (see `unreported`).
    pub(crate) fn report(&mut self, id: EntityId) {
        self.dirty.insert(id);
    }
    /// `slots[to]` names the old position of the unit wanted there.
    /// Follow each cycle in place, marking its finished positions fixed.
    /// Loading a campaign already holds the save and the new map together.
    pub(crate) fn rearrange(&mut self, slots: &mut [u32]) {
        assert_eq!(slots.len(), self.values.len());
        let values: &mut Vec<StoredUnit> = &mut self.values;
        for start in 0..slots.len() {
            let mut to = start;
            loop {
                let from = std::mem::replace(&mut slots[to], to as u32) as usize;
                if from == start {
                    break;
                }
                assert_ne!(from, to, "duplicate unit slot");
                values.swap(to, from);
                to = from;
            }
        }
        for (at, unit) in self.values.iter().enumerate() {
            if let Some(slot) = self
                .owned
                .get_mut(&unit.state.player)
                .and_then(|slots| slots.get_mut(&unit.state.id))
            {
                *slot = at as u32;
            }
        }
    }
    /// Reuse the fallen player's slot index. Detach just the exceptions
    /// (the dead, passengers and specialists) if most of it changes hands.
    /// The caller sets each new owner and journals the change via IndexMut.
    pub(crate) fn change_owners(&mut self, from: PlayerId, to: PlayerId, ids: &[EntityId]) {
        let Some(old) = self.owned.get_mut(&from) else {
            debug_assert!(ids.is_empty());
            return;
        };
        let mut next = ids.iter().peekable();
        let mut passing = if old.len() == ids.len() {
            std::mem::take(old)
        } else if ids.len() > old.len() / 2 {
            let remaining = old
                .extract_if(.., |id, _| next.next_if_eq(&id).is_none())
                .collect();
            std::mem::replace(old, remaining)
        } else {
            old.extract_if(.., |id, _| next.next_if_eq(&id).is_some())
                .collect()
        };
        debug_assert!(passing.keys().eq(ids));
        let target = self.owned.entry(to).or_default();
        if target.len() < passing.len() {
            std::mem::swap(target, &mut passing);
        }
        target.extend(passing);
    }

    pub(crate) fn push(&mut self, unit: StoredUnit) {
        self.dirty.insert(unit.state.id);
        self.owned
            .entry(unit.state.player)
            .or_default()
            .insert(unit.state.id, self.values.len() as u32);
        self.values.push(unit);
    }
    /// `f` of each record named in `work`, whose slots rise and come once
    /// each: workers take separate stretches of the store. The answers keep
    /// the order of `work`. Reports nothing (see `report`).
    pub(crate) fn each_at<T: Sync, R: Send>(
        &mut self,
        work: &[(usize, T)],
        f: impl Fn(&mut StoredUnit, &T) -> R + Sync + Send,
    ) -> Vec<R> {
        // Writing a prepared stride is a short record update. Avoid both
        // the worker handoff and a second result buffer for small batches.
        let parts_needed = work.len() / 1024;
        if parts_needed < 2 {
            return work
                .iter()
                .map(|(at, value)| f(&mut self.values[*at], value))
                .collect();
        }
        let mut parts = Vec::with_capacity(parts_needed);
        let mut rest = &mut self.values[..];
        let mut skipped = 0;
        let mut remaining = work;
        for left in (1..=parts_needed).rev() {
            let (part, tail_work) = remaining.split_at(remaining.len() / left);
            remaining = tail_work;
            let (first, last) = (part[0].0, part[part.len() - 1].0);
            let (_, tail) = rest.split_at_mut(first - skipped);
            let (mine, tail) = tail.split_at_mut(last + 1 - first);
            parts.push((first, mine, part, Vec::with_capacity(part.len())));
            rest = tail;
            skipped = last + 1;
        }
        crate::game_world::parallel::par_each_mut(&mut parts, |(first, mine, part, out)| {
            for (at, value) in *part {
                out.push(f(&mut mine[at - *first], value));
            }
        });
        parts.into_iter().flat_map(|part| part.3).collect()
    }
    pub(crate) fn swap_remove(&mut self, at: usize) -> StoredUnit {
        let removed = self.values.swap_remove(at);
        self.dirty.insert(removed.state.id);
        if let Some(slots) = self.owned.get_mut(&removed.state.player) {
            slots.remove(&removed.state.id);
        }
        if let Some(moved) = self.values.get(at) {
            self.dirty.insert(moved.state.id);
            if let Some(slot) = self
                .owned
                .get_mut(&moved.state.player)
                .and_then(|slots| slots.get_mut(&moved.state.id))
            {
                *slot = at as u32;
            }
        }
        removed
    }
}

/// Report metadata has the same invalidation rule as unit storage. There is
/// deliberately no DerefMut: writes must pass through a journaling method.
#[derive(Debug)]
pub(crate) struct Reports<T> {
    values: IdMap<T>,
    dirty: IdTree,
}
impl<T> Default for Reports<T> {
    fn default() -> Self {
        Self {
            values: IdMap::new(),
            dirty: IdTree::new(),
        }
    }
}
impl<T> Deref for Reports<T> {
    type Target = IdMap<T>;
    fn deref(&self) -> &Self::Target {
        &self.values
    }
}
impl<'a, T> IntoIterator for &'a Reports<T> {
    type Item = (&'a EntityId, &'a T);
    type IntoIter = crate::game_world::IdIter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.values.iter()
    }
}
impl<T> Reports<T> {
    pub(crate) fn insert(&mut self, id: EntityId, value: T) -> Option<T> {
        self.dirty.insert(id);
        self.values.insert(id, value)
    }
    pub(crate) fn remove(&mut self, id: &EntityId) -> Option<T> {
        let value = self.values.remove(id)?;
        self.dirty.insert(*id);
        Some(value)
    }
    pub(crate) fn get_mut(&mut self, id: &EntityId) -> Option<&mut T> {
        let value = self.values.get_mut(id)?;
        self.dirty.insert(*id);
        Some(value)
    }
    pub(crate) fn entry(&mut self, id: EntityId) -> crate::game_world::IdEntry<'_, T> {
        self.dirty.insert(id);
        self.values.entry(id)
    }
    pub(crate) fn mark(&mut self, ids: impl IntoIterator<Item = EntityId>) {
        self.dirty.extend(ids);
    }
    pub(crate) fn take_changes(&mut self) -> IdTree {
        std::mem::take(&mut self.dirty)
    }
}

impl GameWorld {
    /// Player's spatial records in id order, including embarked and dying
    /// units. Counting them does not walk the store or visit other players.
    pub fn player_units(
        &self,
        player: PlayerId,
    ) -> impl ExactSizeIterator<Item = crate::GameUnit> + '_ {
        self.units
            .owned
            .get(&player)
            .map(BTreeMap::values)
            .unwrap_or_default()
            .map(|&slot| self.units[slot as usize].state)
    }

    /// End-of-tick ids whose state, report or storage membership may differ.
    /// Removed ids remain present so adapters can invalidate retained indexes.
    pub fn unit_changes(&self) -> &[EntityId] {
        &self.unit_changes
    }

    /// Storage order is observable when a bounded owner list overflows.
    pub fn unit_storage_slot(&self, id: EntityId) -> Option<usize> {
        self.lookup.get(&id).copied()
    }

    #[inline(never)] // Keep journal publication visible in instruction profiles.
    pub(crate) fn publish_unit_changes(&mut self, changed: &[super::GameUnit]) {
        let ids = &mut self.units.dirty;
        ids.extend(changed.iter().map(|u| u.id));
        ids.extend(self.economy.gatherers.take_changes());
        ids.extend(self.wildlife.take_unit_changes());
        ids.extend(self.economy.cargo.take_changes());
        ids.extend(self.economy.captains.armies.take_changes());
        ids.extend(self.economy.generals.commands.take_changes());
        ids.extend(self.economy.abbots.records.take_changes());
        ids.extend(self.economy.rangers.records.take_changes());
        ids.extend(self.economy.captains.controlled.take_changes());
        ids.extend(self.economy.stewards.controlled.take_changes());
        // A member's movement, attack or HP changes its Captain's company report.
        // Without controlled members, even an initial population needs no
        // per-id lookup. Appended captains need not be revisited themselves.
        if !self.economy.captains.controlled.is_empty() {
            for at in 0..ids.ids.len() {
                if let Some(captain) = self.economy.captains.controlled.get(&ids.ids[at]) {
                    ids.insert(*captain);
                }
            }
        }
        // An army can make thousands of soldiers dirty in one tick. Only
        // its Captain's report can change the General's panel.
        let leaders = &self.economy.generals.leaders;
        if leaders.len() < ids.ids.len() {
            for (&captain, &general) in leaders {
                if ids.contains(captain) {
                    ids.insert(general);
                }
            }
        } else {
            for at in 0..ids.ids.len() {
                if let Some(&general) = leaders.get(&ids.ids[at]) {
                    ids.insert(general);
                }
            }
        }
        ids.publish(&mut self.unit_changes);
    }
}

#[cfg(test)]
mod tests;

impl<T> Reports<T> {
    pub(crate) fn storage_bytes(&self) -> usize {
        self.values.storage_bytes() + self.dirty.storage_bytes()
    }
}
