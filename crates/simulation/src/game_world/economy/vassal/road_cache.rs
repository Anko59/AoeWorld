//! Lookup-only answers kept for the life of one road plan.
use crate::game_world::visibility::TileHasher;
use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{BuildHasherDefault, Hash},
};

pub(super) type Lookup<K, V> = HashMap<K, V, BuildHasherDefault<TileHasher>>;

// Each question keeps the first 65,536 answers of the plan. Later
// misses read the live world again. Keep the answer in the table itself.
pub(super) struct Store<K> {
    values: Lookup<K, bool>,
}

impl<K> Default for Store<K> {
    fn default() -> Self {
        Self {
            values: Lookup::default(),
        }
    }
}

/// A store lent to one poll, which reads it through `&self`.
pub(super) struct Memo<K>(RefCell<Store<K>>);

impl<K> Default for Memo<K> {
    fn default() -> Self {
        Self::lend(Store::default())
    }
}

impl<K> Memo<K> {
    pub(super) fn lend(store: Store<K>) -> Self {
        Self(RefCell::new(store))
    }
    pub(super) fn keep(self) -> Store<K> {
        self.0.into_inner()
    }
}

impl<K: Copy + Eq + Hash> Memo<K> {
    pub(super) fn get(&self, key: K, read: impl FnOnce() -> bool) -> bool {
        let mut store = self.0.borrow_mut();
        if store.values.len() == 65_536 {
            return store.values.get(&key).copied().unwrap_or_else(read);
        }
        *store.values.entry(key).or_insert_with(read)
    }
}

#[cfg(test)]
#[path = "../../tests/economy/vassal/road_cache.rs"]
mod tests;
