//! Chunk-shared collision snapshots. Route searches pin collision without
//! retaining resource amounts or copying the growing history on refresh.
use super::ResourceOverlay;
use crate::{CHUNK_TILES, ResourceNode};
use aoe_core::TileCoord;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

mod decks;
#[cfg(test)]
#[path = "navigation/tests/monotone.rs"]
mod monotone_tests;
mod occupied;
mod recent;
use occupied::Occupied;

type Key = (i32, i32);
const SHARDS: usize = 64;
type ChunkTable = crate::FastMap<Key, Arc<CollisionChunk>>;
type Shard = Arc<ChunkTable>;
type PortalShard = Arc<crate::FastMap<Key, [u8; 32]>>;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct CollisionChunk {
    stamp: [u8; 32],
    occupied: Occupied,
    depleted: BTreeSet<u64>,
    bridges: decks::Decks,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct CollisionSnapshot {
    shards: Arc<[Shard; SHARDS]>,
    // A portal graph reads its chunk and one tile beyond its edges. Keep
    // this projection separate so a border change only copies one shard
    // of the authoritative collision table.
    graphs: Arc<[PortalShard; SHARDS]>,
    stamp: [u8; 32],
    bridge_tiles: usize,
    /// The chunks holding a deck tile. Nearly every tile of a map is far
    /// from any bridge; this answers those without a shard lookup.
    bridge_chunks: Arc<BridgeChunks>,
    /// Identity of the bridges alone, all zero without one.
    bridge_stamp: [u8; 32],
}

/// Sorted chunk keys and a 4,096-bit filter of them: a clear bit proves a
/// chunk holds no deck tile with one load, the common answer of route
/// expansions and body sweeps.
#[derive(Clone, Debug, Eq, PartialEq)]
struct BridgeChunks {
    keys: Vec<Key>,
    filter: [u64; 64],
}

impl Default for BridgeChunks {
    fn default() -> Self {
        Self {
            keys: Vec::new(),
            filter: [0; 64],
        }
    }
}

impl BridgeChunks {
    #[inline(always)]
    fn bit(key: Key) -> (usize, u64) {
        let hash =
            (key.0 as u32).wrapping_mul(0x9e37_79b9) ^ (key.1 as u32).wrapping_mul(0x85eb_ca6b);
        let bit = (hash >> 20) as usize;
        (bit >> 6, 1 << (bit & 63))
    }

    #[inline(always)]
    fn contains(&self, key: Key) -> bool {
        let (word, mask) = Self::bit(key);
        self.filter[word] & mask != 0 && self.keys.binary_search(&key).is_ok()
    }

    fn set(&mut self, key: Key, bridged: bool) {
        match (self.keys.binary_search(&key), bridged) {
            (Ok(index), false) => {
                self.keys.remove(index);
            }
            (Err(index), true) => self.keys.insert(index, key),
            _ => return,
        }
        self.filter = [0; 64];
        for &key in &self.keys {
            let (word, mask) = Self::bit(key);
            self.filter[word] |= mask;
        }
    }
}

impl Default for CollisionSnapshot {
    fn default() -> Self {
        let empty = Arc::default();
        Self {
            shards: Arc::new(std::array::from_fn(|_| Arc::clone(&empty))),
            graphs: Arc::new(std::array::from_fn(|_| Arc::default())),
            stamp: [0; 32],
            bridge_tiles: 0,
            bridge_chunks: Arc::default(),
            bridge_stamp: [0; 32],
        }
    }
}

fn key(tile: TileCoord) -> Key {
    (
        tile.x.div_euclid(CHUNK_TILES),
        tile.y.div_euclid(CHUNK_TILES),
    )
}

impl CollisionSnapshot {
    fn shard(key: Key) -> usize {
        ((key.0 as u32).wrapping_mul(31) ^ key.1 as u32) as usize % SHARDS
    }

    /// The chunk of `key` when it holds a deck tile.
    #[inline]
    fn bridge_chunk(&self, key: Key) -> Option<&Arc<CollisionChunk>> {
        if self.bridge_tiles == 0 || !self.bridge_chunks.contains(key) {
            return None;
        }
        self.chunk(key)
    }

    fn chunk(&self, key: Key) -> Option<&Arc<CollisionChunk>> {
        self.shards[Self::shard(key)].get(&key)
    }

    fn update_graphs(&mut self, tile: TileCoord, change: &[u8; 32]) {
        let low = key(TileCoord::new(tile.x - 1, tile.y - 1));
        let high = key(TileCoord::new(tile.x + 1, tile.y + 1));
        let shards = Arc::make_mut(&mut self.graphs);
        for y in low.1..=high.1 {
            for x in low.0..=high.0 {
                let at = (x, y);
                let shard = Arc::make_mut(&mut shards[Self::shard(at)]);
                let stamp = shard.entry(at).or_default();
                for (local, byte) in stamp.iter_mut().zip(change) {
                    *local ^= byte;
                }
                if *stamp == [0; 32] {
                    shard.remove(&at);
                }
            }
        }
    }

    fn chunk_mut(&mut self, key: Key) -> &mut CollisionChunk {
        let shards = Arc::make_mut(&mut self.shards);
        let shard = Arc::make_mut(&mut shards[Self::shard(key)]);
        Arc::make_mut(shard.entry(key).or_default())
    }

    #[inline(always)]
    fn blocks_tile(&self, tile: TileCoord) -> bool {
        let at = key(tile);
        recent::read(&self.shards[Self::shard(at)], at, |chunk| {
            chunk.is_some_and(|chunk| chunk.occupied.contains_key(&tile))
        })
    }

    #[inline(always)]
    fn blocks_node(&self, node: ResourceNode) -> bool {
        // Fish lie below a completed deck; water itself controls land access.
        !matches!(
            node.object,
            crate::ObjectKind::ShoreFish | crate::ObjectKind::DeepFish
        ) && {
            let at = key(node.tile);
            !recent::read(&self.shards[Self::shard(at)], at, |chunk| {
                chunk.is_some_and(|chunk| chunk.depleted.contains(&node.id))
            })
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct CollisionState {
    // The mutable overlay alone needs the complete set for its capacity check.
    pub(crate) obstacles: BTreeSet<TileCoord>,
    snapshot: CollisionSnapshot,
}

impl ResourceOverlay {
    pub(super) fn bridge_tile_count(&self) -> usize {
        self.navigation_state.snapshot.bridge_tiles
    }
    pub(crate) fn bridge_in_chunk(&self, chunk: (i32, i32)) -> bool {
        self.navigation_state
            .snapshot
            .bridge_chunk(chunk)
            .is_some_and(|c| !c.bridges.is_empty())
    }
    /// Whether a chunk holding a deck tile covers any tile within one of
    /// `tile` (a necessary condition for a deck link beside it).
    pub fn bridge_near(&self, tile: TileCoord) -> bool {
        let snapshot = &self.navigation_state.snapshot;
        if snapshot.bridge_tiles == 0 {
            return false;
        }
        let (low, high) = (
            key(TileCoord::new(tile.x - 1, tile.y - 1)),
            key(TileCoord::new(tile.x + 1, tile.y + 1)),
        );
        (low.1..=high.1).any(|y| (low.0..=high.0).any(|x| snapshot.bridge_chunks.contains((x, y))))
    }

    /// Neighbour direction bits of a completed raster deck tile.
    #[inline]
    pub fn bridge_connections(&self, tile: TileCoord) -> Option<u16> {
        self.navigation_state
            .snapshot
            .bridge_chunk(key(tile))?
            .bridges
            .mask(tile)
    }

    /// Capture collision only, sharing its table independently of resource
    /// history. Later writes copy the fixed table, one shard and one chunk.
    pub(crate) fn navigation_snapshot(&self) -> Self {
        Self {
            remaining: BTreeMap::new(),
            starting_count: 0,
            starting_chunks: Default::default(),
            changed_tiles: Default::default(),
            replenished: 0,
            revision: self.revision,
            navigation_state: Box::new(CollisionState {
                obstacles: BTreeSet::new(),
                snapshot: self.navigation_state.snapshot.clone(),
            }),
        }
    }

    pub(crate) fn collision_blocks_tile(&self, tile: TileCoord) -> bool {
        self.navigation_state.snapshot.blocks_tile(tile)
    }

    pub(crate) fn collision_blocks_node(&self, node: ResourceNode) -> bool {
        self.navigation_state.snapshot.blocks_node(node)
    }

    pub(crate) fn navigation_stamp(&self) -> [u8; 32] {
        self.navigation_state.snapshot.stamp
    }

    /// The chunks whose portal graph reads other ground than on `older`.
    pub(crate) fn graphs_changed_since(&self, older: &Self) -> Vec<Key> {
        let now = &self.navigation_state.snapshot.graphs;
        let old = &older.navigation_state.snapshot.graphs;
        let mut changed = Vec::new();
        for (now, old) in now.iter().zip(old.iter()) {
            if Arc::ptr_eq(now, old) {
                continue;
            }
            let edited = now
                .iter()
                .filter(|&(key, stamp)| old.get(key) != Some(stamp));
            changed.extend(edited.map(|(key, _)| *key));
            changed.extend(old.keys().filter(|key| !now.contains_key(*key)));
        }
        changed.sort_unstable();
        changed
    }

    /// Prove that an old positive path witness survives. Openings preserve
    /// walkability; bridge edits are conservatively treated as invalidating.
    pub(crate) fn navigation_preserves_walkability(&self, older: &Self) -> bool {
        let (now, old) = (
            &self.navigation_state.snapshot,
            &older.navigation_state.snapshot,
        );
        if now.stamp == old.stamp {
            return true;
        }
        for (current, previous) in now.shards.iter().zip(old.shards.iter()) {
            if Arc::ptr_eq(current, previous) {
                continue;
            }
            for (key, chunk) in current.iter() {
                if let Some(before) = previous.get(key) {
                    if Arc::ptr_eq(chunk, before) {
                        continue;
                    }
                    if !chunk.occupied.is_subset_of(&before.occupied)
                        || !before.depleted.is_subset(&chunk.depleted)
                        || before.bridges != chunk.bridges
                    {
                        return false;
                    }
                } else if !chunk.occupied.is_empty() || !chunk.bridges.is_empty() {
                    return false;
                }
            }
            for (key, chunk) in previous.iter() {
                if !current.contains_key(key)
                    && (!chunk.depleted.is_empty() || !chunk.bridges.is_empty())
                {
                    return false;
                }
            }
        }
        true
    }

    pub(crate) fn navigation_toggle(&mut self, tile: TileCoord, domain: u8, identity: u64) {
        let mut hash = blake3::Hasher::new();
        hash.update(&[domain]);
        hash.update(&identity.to_le_bytes());
        hash.update(&tile.x.to_le_bytes());
        hash.update(&tile.y.to_le_bytes());
        let change = hash.finalize();
        let snapshot = &mut self.navigation_state.snapshot;
        if domain == 4 {
            for (bridges, byte) in snapshot.bridge_stamp.iter_mut().zip(change.as_bytes()) {
                *bridges ^= byte;
            }
            if snapshot
                .chunk(key(tile))
                .is_some_and(|chunk| chunk.bridges.mask(tile).is_some())
            {
                snapshot.bridge_tiles -= 1;
            } else {
                snapshot.bridge_tiles += 1;
            }
        }
        snapshot.update_graphs(tile, change.as_bytes());
        let chunk = snapshot.chunk_mut(key(tile));
        if domain == 4 {
            chunk.bridges.toggle(tile, identity as u16);
        } else if domain == 2 {
            if !chunk.depleted.remove(&identity) {
                chunk.depleted.insert(identity);
            }
        } else {
            let flag = if domain == 1 { 1 } else { 2 };
            let present = chunk.occupied.toggle(tile, flag);
            if domain == 3 {
                if present {
                    chunk.depleted.remove(&identity);
                } else {
                    chunk.depleted.insert(identity);
                }
            }
        }
        for (local, byte) in chunk.stamp.iter_mut().zip(change.as_bytes()) {
            *local ^= byte;
        }
        let bridged = !chunk.bridges.is_empty();
        let empty = chunk.stamp == [0; 32]
            && chunk.occupied.is_empty()
            && chunk.depleted.is_empty()
            && !bridged;
        for (global, byte) in snapshot.stamp.iter_mut().zip(change.as_bytes()) {
            *global ^= byte;
        }
        if empty {
            let shards = Arc::make_mut(&mut snapshot.shards);
            Arc::make_mut(&mut shards[CollisionSnapshot::shard(key(tile))]).remove(&key(tile));
        }
        if domain == 4 && snapshot.bridge_chunks.contains(key(tile)) != bridged {
            Arc::make_mut(&mut snapshot.bridge_chunks).set(key(tile), bridged);
        }
    }

    /// Identity of the complete set of collision deltas visible from the
    /// chunk's portal build. Each delta includes absolute tile coordinates.
    pub(crate) fn navigation_key(&self, key: Key) -> [u8; 32] {
        self.navigation_state.snapshot.graphs[CollisionSnapshot::shard(key)]
            .get(&key)
            .copied()
            .unwrap_or_default()
    }

    /// The collision fingerprint of `key` alone: zero while it reads as the
    /// empty overlay's.
    pub(crate) fn navigation_chunk_stamp(&self, key: Key) -> [u8; 32] {
        self.navigation_state
            .snapshot
            .chunk(key)
            .map_or([0; 32], |chunk| chunk.stamp)
    }

    pub(crate) fn rebuild_navigation(&mut self) {
        self.navigation_state.snapshot = CollisionSnapshot::default();
        let changes = self
            .remaining
            .iter()
            .map(|(id, amount)| (*id, *amount))
            .collect::<Vec<_>>();
        for (id, amount) in changes {
            let starting = ResourceNode::starting_from_id(id).is_some();
            let tile = TileCoord::new(
                ((id >> 1) & 0x3_ffff) as i32,
                ((id >> 19) & 0x3_ffff) as i32,
            );
            if (starting && amount > 0) || (!starting && amount == 0) {
                self.navigation_toggle(tile, if starting { 3 } else { 2 }, id);
            } else if starting && amount == 0 {
                self.navigation_state
                    .snapshot
                    .chunk_mut(key(tile))
                    .depleted
                    .insert(id);
            }
        }
    }
}

#[cfg(test)]
mod tests;
