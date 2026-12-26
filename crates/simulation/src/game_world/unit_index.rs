//! Dense `EntityId -> unit slot` index. Entity ids are allocated sequentially,
//! so a flat vector replaces the ordered map on the per-mover hot path.
use aoe_core::{EntityId, PlayerId};
use std::ops::Index;

mod chunk_buckets;
mod id_map;
mod id_set;
mod id_sets;
#[cfg(test)]
mod owner_tests;
pub(crate) mod presence;
mod query;
mod store;
pub(crate) use chunk_buckets::ChunkBuckets;
pub(crate) use id_map::{Entry as IdEntry, IdMap, Iter as IdIter};
pub(crate) use id_set::IdSet;
pub use id_sets::IdList;
pub(crate) use id_sets::IdTree;
pub(crate) use presence::ChunkPresence;

const VACANT: usize = usize::MAX;

#[derive(Clone, Debug, Default)]
pub(crate) struct UnitIndex {
    slots: Vec<usize>,
    /// A player id per slot key. Keep it separate so a crowded contact
    /// search can skip own units without reading either slots or units.
    owners: Vec<PlayerId>,
}

impl UnitIndex {
    pub(crate) const fn new() -> Self {
        Self {
            slots: Vec::new(),
            owners: Vec::new(),
        }
    }

    pub(crate) fn get(&self, id: &EntityId) -> Option<&usize> {
        self.slots
            .get(id.0 as usize)
            .filter(|slot| **slot != VACANT)
    }

    pub(crate) fn contains_key(&self, id: &EntityId) -> bool {
        self.get(id).is_some()
    }

    /// Only for ids held in the spatial buckets. A transfer removes and
    /// re-inserts the unit, and a corpse keeps its owner until removal.
    #[inline]
    pub(crate) fn bucket_owner(&self, id: EntityId) -> PlayerId {
        debug_assert!(self.contains_key(&id));
        self.owners[id.0 as usize]
    }

    pub(crate) fn insert(&mut self, id: EntityId, slot: usize, owner: PlayerId) {
        let at = id.0 as usize;
        if at >= self.slots.len() {
            self.slots.resize(at + 1, VACANT);
            self.owners.resize(at + 1, PlayerId(0));
        }
        self.slots[at] = slot;
        self.owners[at] = owner;
    }

    pub(crate) fn remove(&mut self, id: &EntityId) -> Option<usize> {
        let slot = self.slots.get_mut(id.0 as usize)?;
        (*slot != VACANT).then(|| std::mem::replace(slot, VACANT))
    }
}

impl Index<&EntityId> for UnitIndex {
    type Output = usize;

    fn index(&self, id: &EntityId) -> &usize {
        // A vacant slot holds `usize::MAX`, which fails the caller's own bounds check.
        &self.slots[id.0 as usize]
    }
}

impl UnitIndex {
    pub(crate) fn storage_bytes(&self) -> usize {
        use super::changes::memory::vector;
        vector(&self.slots) + vector(&self.owners)
    }
}
