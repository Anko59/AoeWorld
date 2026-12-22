//! A short observation window, reclaimed on events. A refreshed entry keeps
//! its queue slot until that slot comes due. This way a burst in one fight
//! only updates its timestamp, and maintenance is amortized over entries.
use aoe_core::REFERENCE_HZ;
use std::{
    collections::{VecDeque, hash_map::Entry},
    hash::Hash,
};

pub(super) const QUIET: u64 = 30 * REFERENCE_HZ as u64;

#[derive(Debug)]
pub(super) struct Recent<K, V> {
    rows: aoe_map::FastMap<K, (u64, V)>,
    expiry: VecDeque<(u64, K)>,
}

impl<K, V> Default for Recent<K, V> {
    fn default() -> Self {
        Self {
            rows: aoe_map::FastMap::default(),
            expiry: VecDeque::new(),
        }
    }
}

impl<K: Copy + Eq + Hash, V> Recent<K, V> {
    pub(super) fn get(&self, key: K, now: u64) -> Option<(&V, u64)> {
        let (last, value) = self.rows.get(&key)?;
        (now - *last < QUIET).then_some((value, *last))
    }

    pub(super) fn touch(&mut self, key: K, now: u64, start: impl FnOnce() -> V) -> &mut V {
        while let Some(&(due, oldest)) = self.expiry.front()
            && due <= now
        {
            self.expiry.pop_front();
            if self.get(oldest, now).is_some() {
                self.expiry.push_back((now + QUIET, oldest));
            } else {
                self.rows.remove(&oldest);
            }
        }
        let row = match self.rows.entry(key) {
            Entry::Occupied(entry) => {
                let row = entry.into_mut();
                if now - row.0 >= QUIET {
                    row.1 = start();
                }
                row.0 = now;
                row
            }
            Entry::Vacant(entry) => {
                self.expiry.push_back((now + QUIET, key));
                entry.insert((now, start()))
            }
        };
        &mut row.1
    }
}
