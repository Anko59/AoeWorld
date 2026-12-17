//! Movement asks whether a unit attacks much more often than combat
//! changes that answer. Keep one bit per allocated identity for those
//! probes. The tree still supplies canonical iteration and hashing.
use super::{Attacker, acquisition::marks::Marks};
use aoe_core::EntityId;
use std::collections::{BTreeMap, btree_map};

#[derive(Debug, Default)]
pub(crate) struct Attackers {
    active: Marks,
    orders: BTreeMap<EntityId, Attacker>,
}

impl Attackers {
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
    type Target = BTreeMap<EntityId, Attacker>;

    fn deref(&self) -> &Self::Target {
        &self.orders
    }
}

impl<'a> IntoIterator for &'a Attackers {
    type Item = (&'a EntityId, &'a Attacker);
    type IntoIter = btree_map::Iter<'a, EntityId, Attacker>;

    fn into_iter(self) -> Self::IntoIter {
        self.orders.iter()
    }
}

#[cfg(test)]
mod tests;
