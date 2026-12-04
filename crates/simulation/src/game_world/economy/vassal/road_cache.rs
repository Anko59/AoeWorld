//! Lookup-only answers kept for the life of one road plan.
use crate::game_world::visibility::TileHasher;
use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{BuildHasherDefault, Hash},
};

pub(super) type Lookup<K, V> = HashMap<K, V, BuildHasherDefault<TileHasher>>;

// Store only the answers a plan has discovered. A 16-bit slot addresses
// the same 65,536 values that the fixed arena held.
pub(super) struct Store<K> {
    indices: Lookup<K, u16>,
    values: Vec<bool>,
}

impl<K> Default for Store<K> {
    fn default() -> Self {
        Self {
            indices: Lookup::default(),
            values: Vec::new(),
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
        let known = {
            let store = self.0.borrow();
            store
                .indices
                .get(&key)
                .map(|&at| store.values[usize::from(at)])
        };
        if let Some(known) = known {
            return known;
        }
        let value = read();
        let mut store = self.0.borrow_mut();
        // A miss still returns the live answer if no slot can represent it.
        if let Ok(at) = u16::try_from(store.values.len()) {
            store.values.push(value);
            store.indices.insert(key, at);
        }
        value
    }
}

#[cfg(test)]
#[path = "../../tests/economy/vassal/road_cache.rs"]
mod tests;
