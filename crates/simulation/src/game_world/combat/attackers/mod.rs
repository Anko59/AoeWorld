//! Movement asks whether a unit attacks much more often than combat
//! changes that answer. Keep one bit per allocated identity for those
//! probes. The tree still supplies canonical iteration and hashing.
use super::{Attacker, acquisition::marks::Marks};
use crate::game_world::IdMap;
use aoe_core::EntityId;

#[derive(Debug, Default)]
pub(crate) struct Attackers {
    active: Marks,
    orders: IdMap<Attacker>,
}

impl Attackers {
    pub(crate) fn storage_bytes(&self) -> usize {
        self.active.storage_bytes() + self.orders.storage_bytes()
    }

    pub(crate) fn contains_key(&self, id: &EntityId) -> bool {
        self.active.contains(*id)
    }

    pub(crate) fn get(&self, id: &EntityId) -> Option<&Attacker> {
        if !self.contains_key(id) {
            return None;
        }
        self.orders.get(id)
    }

    pub(crate) fn get_mut(&mut self, id: &EntityId) -> Option<&mut Attacker> {
        if !self.contains_key(id) {
            return None;
        }
        self.orders.get_mut(id)
    }

    pub(crate) fn insert(&mut self, id: EntityId, order: Attacker) {
        self.active.insert(id);
        self.orders.insert(id, order);
    }

    pub(crate) fn remove(&mut self, id: &EntityId) -> Option<Attacker> {
        if !self.contains_key(id) {
            return None;
        }
        self.active.remove(*id);
        self.orders.remove(id)
    }
}

// Read-only access for iterators and indexing. Only insert and remove
// above may change the set of keys.
impl std::ops::Deref for Attackers {
    type Target = IdMap<Attacker>;

    fn deref(&self) -> &Self::Target {
        &self.orders
    }
}

impl<'a> IntoIterator for &'a Attackers {
    type Item = (&'a EntityId, &'a Attacker);
    type IntoIter = crate::game_world::IdIter<'a, Attacker>;

    fn into_iter(self) -> Self::IntoIter {
        self.orders.iter()
    }
}

#[cfg(test)]
mod tests;
