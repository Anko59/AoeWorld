use aoe_core::{TileCoord, TileRect};
use aoe_map::MovementOutcome;
use std::{
    collections::{BTreeMap, BTreeSet},
    mem::size_of,
};

pub(crate) const MAX_NAVIGATION_CACHE_BYTES: usize = 128 * 1024 * 1024;
/// Entries retained at once: a ground change reads the ground of them all, so
/// the count, not only the bytes, is bounded.
pub(crate) const MAX_NAVIGATION_CACHE_ENTRIES: usize = 8_192;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NavigationCacheUsage {
    pub entries: usize,
    /// Logical bytes charged for cached outcomes. This includes the modeled
    /// entry, recency key and path payload but excludes allocator/tree overhead.
    pub retained_bytes: usize,
    /// Logical payload budget; this is not a hard resident-process cap.
    pub limit_bytes: usize,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Key {
    /// Ships and land units read different ground: water, and land.
    profile: (bool, aoe_core::PlayerId),
    origin: TileCoord,
    destination: TileCoord,
}

#[derive(Debug)]
struct Entry {
    outcome: MovementOutcome,
    /// Planner work that produced the outcome from a fresh search.
    work: u32,
    /// Its place in `NavigationCache::grounds`.
    slot: usize,
    bytes: usize,
    last_used: u64,
}

// Inspection and consumption share the same deterministic admission rule.
fn affordable(entry: &Entry, budget: u32) -> bool {
    entry.work <= budget
}

/// Bounded, non-canonical cache of already-planned map segments. Its byte
/// limit accounts for logical entry, recency key and path payload bytes;
/// allocator and tree metadata remain outside the reported budget. An entry records the
/// planner work its outcome cost and answers only a caller that could afford
/// that work; the caller charges it, so a hit and a fresh search leave the
/// same canonical planning budget. A ground change drops only the entries
/// whose explored area it touches: outside that area the search would read
/// the same ground and prove the same outcome.
#[derive(Debug)]
pub(crate) struct NavigationCache {
    #[cfg(test)]
    eviction_candidates: usize,
    entries: BTreeMap<Key, Entry>,
    /// Same ordering as the old eviction scan, including saturated-clock ties.
    recency: BTreeSet<(u64, Key)>,
    /// The ground each outcome depends on (`RoutePlanner::explored_area`), in
    /// one row: every building placed and every tree felled reads them all.
    grounds: Vec<(TileRect, Key)>,
    retained_bytes: usize,
    clock: u64,
    limit_bytes: usize,
}

impl Default for NavigationCache {
    fn default() -> Self {
        Self::with_limit(MAX_NAVIGATION_CACHE_BYTES)
    }
}

impl NavigationCache {
    /// Inspect an affordable answer without changing recency. A caller that
    /// accepts a proof still consumes it through `get`, exactly as an order does.
    pub(crate) fn peek(
        &self,
        profile: (bool, aoe_core::PlayerId),
        origin: TileCoord,
        destination: TileCoord,
        budget: u32,
    ) -> Option<(&MovementOutcome, u32)> {
        self.entries
            .get(&Key {
                profile,
                origin,
                destination,
            })
            .filter(|entry| affordable(entry, budget))
            .map(|entry| (&entry.outcome, entry.work))
    }

    fn with_limit(limit_bytes: usize) -> Self {
        Self {
            #[cfg(test)]
            eviction_candidates: 0,
            entries: BTreeMap::new(),
            recency: BTreeSet::new(),
            grounds: Vec::new(),
            retained_bytes: 0,
            clock: 0,
            limit_bytes,
        }
    }

    pub(crate) fn get(
        &mut self,
        profile: (bool, aoe_core::PlayerId),
        origin: TileCoord,
        destination: TileCoord,
        budget: u32,
    ) -> Option<(MovementOutcome, u32)> {
        self.clock = self.clock.saturating_add(1);
        self.entries
            .get_mut(&Key {
                profile,
                origin,
                destination,
            })
            .filter(|entry| affordable(entry, budget))
            .map(|entry| {
                let key = Key {
                    profile,
                    origin,
                    destination,
                };
                self.recency.remove(&(entry.last_used, key));
                entry.last_used = self.clock;
                self.recency.insert((entry.last_used, key));
                (entry.outcome.clone(), entry.work)
            })
    }

    pub(crate) fn insert(
        &mut self,
        profile: (bool, aoe_core::PlayerId),
        origin: TileCoord,
        destination: TileCoord,
        work: u32,
        area: TileRect,
        outcome: MovementOutcome,
    ) {
        if matches!(outcome, MovementOutcome::BudgetExceeded) {
            return;
        }
        let key = Key {
            profile,
            origin,
            destination,
        };
        let bytes = outcome_bytes(&outcome);
        if bytes > self.limit_bytes {
            return;
        }
        self.clock = self.clock.saturating_add(1);
        self.remove(&key);
        while self.retained_bytes.saturating_add(bytes) > self.limit_bytes
            || self.entries.len() >= MAX_NAVIGATION_CACHE_ENTRIES
        {
            #[cfg(test)]
            {
                self.eviction_candidates += 1;
            }
            let Some(&(_, eviction)) = self.recency.first() else {
                break;
            };
            self.remove(&eviction);
        }
        self.retained_bytes = self.retained_bytes.saturating_add(bytes);
        self.recency.insert((self.clock, key));
        self.entries.insert(
            key,
            Entry {
                outcome,
                work,
                slot: self.grounds.len(),
                bytes,
                last_used: self.clock,
            },
        );
        self.grounds.push((area, key));
    }

    fn remove(&mut self, key: &Key) {
        let Some(entry) = self.entries.remove(key) else {
            return;
        };
        self.recency.remove(&(entry.last_used, *key));
        self.retained_bytes = self.retained_bytes.saturating_sub(entry.bytes);
        self.grounds.swap_remove(entry.slot);
        // The last ground of the row took the free place.
        if let Some((_, moved)) = self.grounds.get(entry.slot)
            && let Some(moved) = self.entries.get_mut(moved)
        {
            moved.slot = entry.slot;
        }
    }

    /// Drops the outcomes that depend on ground inside `changes`, in one scan.
    pub(crate) fn invalidate_all(&mut self, changes: &[TileRect]) {
        let overlaps = |area: &TileRect| {
            changes.iter().any(|changed| {
                area.min.x < changed.max.x
                    && changed.min.x < area.max.x
                    && area.min.y < changed.max.y
                    && changed.min.y < area.max.y
            })
        };
        self.drop_where(|area, _| overlaps(area));
    }

    /// Drops the answers whose origin and destination `stale` names.
    pub(crate) fn forget(&mut self, stale: impl Fn(TileCoord, TileCoord) -> bool) {
        self.drop_where(|_, key| stale(key.origin, key.destination));
    }

    fn drop_where(&mut self, stale: impl Fn(&TileRect, &Key) -> bool) {
        let grounds = self.grounds.iter();
        let dropped: Vec<Key> = grounds
            .filter(|(area, key)| stale(area, key))
            .map(|&(_, key)| key)
            .collect();
        for key in dropped {
            self.remove(&key);
        }
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.recency.clear();
        self.grounds.clear();
        self.retained_bytes = 0;
    }

    pub(crate) fn usage(&self) -> NavigationCacheUsage {
        NavigationCacheUsage {
            entries: self.entries.len(),
            retained_bytes: self.retained_bytes,
            limit_bytes: self.limit_bytes,
        }
    }

    #[cfg(test)]
    pub(crate) fn entry_count(&self) -> usize {
        self.entries.len()
    }
}

fn outcome_bytes(outcome: &MovementOutcome) -> usize {
    let path_bytes = match outcome {
        MovementOutcome::Path(path) => path.tiles.capacity().saturating_mul(size_of::<TileCoord>()),
        MovementOutcome::InvalidDestination
        | MovementOutcome::Unreachable
        | MovementOutcome::BudgetExceeded => 0,
    };
    size_of::<Entry>()
        .saturating_add(size_of::<(u64, Key)>())
        .saturating_add(path_bytes)
}

#[cfg(test)]
mod tests;
