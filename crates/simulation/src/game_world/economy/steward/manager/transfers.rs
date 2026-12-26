//! The villagers walking to another domain, by worker and by destination:
//! a destination's visit reads only its own arrivals, not every transfer of
//! the realm.
use crate::game_world::{IdList, IdMap};
use aoe_core::EntityId;

#[derive(Debug, Default)]
pub(crate) struct Transfers {
    destination: IdMap<EntityId>,
    arriving: IdMap<IdList>,
}

impl Transfers {
    pub(crate) fn insert(&mut self, worker: EntityId, dest: EntityId) {
        if let Some(old) = self.destination.insert(worker, dest) {
            self.unlink(worker, old);
        }
        self.arriving.entry(dest).or_default().insert(worker);
    }

    pub(crate) fn remove(&mut self, worker: &EntityId) {
        if let Some(dest) = self.destination.remove(worker) {
            self.unlink(*worker, dest);
        }
    }

    fn unlink(&mut self, worker: EntityId, dest: EntityId) {
        if let Some(workers) = self.arriving.get_mut(&dest) {
            workers.remove(&worker);
            if workers.is_empty() {
                self.arriving.remove(&dest);
            }
        }
    }

    pub(crate) fn contains_key(&self, worker: &EntityId) -> bool {
        self.destination.contains_key(worker)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.destination.is_empty()
    }

    pub(crate) fn len(&self) -> usize {
        self.destination.len()
    }

    /// Every transfer, by worker.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&EntityId, &EntityId)> {
        self.destination.iter()
    }

    /// The workers walking to `dest`.
    pub(crate) fn to(&self, dest: EntityId) -> impl Iterator<Item = EntityId> + '_ {
        self.arriving.get(&dest).into_iter().flatten().copied()
    }

    /// The destinations with at least one transfer.
    pub(crate) fn destinations(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.arriving.keys().copied()
    }

    /// Places reserved by workers already on their way.
    pub(crate) fn incoming(&self, dest: EntityId) -> usize {
        let n = self.arriving.get(&dest).map_or(0, IdList::len);
        #[cfg(test)]
        assert_eq!(
            n,
            self.destination.values().filter(|&&id| id == dest).count(),
            "a transfer did not reserve exactly one place"
        );
        n
    }
}
