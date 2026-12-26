use aoe_map::CompactChunk;
use serde::Serialize;
use std::collections::BTreeMap;

pub const MAX_GENERATED_TERRAIN_CACHE_BYTES: usize = 512 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct Usage {
    pub entries: usize,
    pub resident_bytes: usize,
    pub limit_bytes: usize,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Key {
    pub content_hash: String,
    pub x: i32,
    pub y: i32,
}

/// The LRU still admits and evicts by uncompressed capacity. Compression
/// buys back memory even after a camera has traversed the entire map.
#[derive(Clone, Debug)]
pub(crate) enum Payload {
    Plain(CompactChunk),
    Packed {
        x: i32,
        y: i32,
        bytes: std::sync::Arc<[u8]>,
        length: usize,
        capacity: usize,
    },
}

impl Payload {
    /// Called off the tick, on the same worker that composes the chunk.
    pub(crate) fn new(chunk: CompactChunk) -> Self {
        use flate2::{Compression, write::DeflateEncoder};
        use std::io::Write;
        let text = &chunk.payload_hex;
        if text.len() < 4096 {
            return Self::Plain(chunk);
        }
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
        if encoder.write_all(text.as_bytes()).is_ok()
            && let Ok(bytes) = encoder.finish()
            && bytes.len() + 2 * size_of::<usize>() < text.len()
        {
            return Self::Packed {
                x: chunk.x,
                y: chunk.y,
                bytes: bytes.into(),
                length: text.len(),
                capacity: text.capacity(),
            };
        }
        Self::Plain(chunk)
    }

    fn bytes(&self) -> usize {
        match self {
            Self::Plain(chunk) => chunk.payload_hex.capacity(),
            Self::Packed { bytes, .. } => bytes.len() + 2 * size_of::<usize>(),
        }
    }

    fn charge(&self) -> usize {
        match self {
            Self::Plain(chunk) => chunk.payload_hex.capacity(),
            Self::Packed { capacity, .. } => *capacity,
        }
    }

    /// The caller has released the cache lock before decoding. A failed
    /// decode is a miss and the caller can regenerate the immutable chunk.
    pub(crate) fn expand(self) -> Option<CompactChunk> {
        use std::io::Read;
        match self {
            Self::Plain(chunk) => Some(chunk),
            Self::Packed {
                x,
                y,
                bytes,
                length,
                ..
            } => {
                let mut payload_hex = String::with_capacity(length);
                flate2::read::DeflateDecoder::new(&bytes[..])
                    .take(length as u64 + 1)
                    .read_to_string(&mut payload_hex)
                    .ok()?;
                (payload_hex.len() == length).then_some(CompactChunk { x, y, payload_hex })
            }
        }
    }
}

#[derive(Clone, Debug)]
struct Entry {
    chunk: Payload,
    resident_bytes: usize,
    charge: usize,
    last_used: u64,
}

#[derive(Debug)]
pub struct TerrainCache {
    entries: BTreeMap<Key, Entry>,
    resident_bytes: usize,
    charged: usize,
    clock: u64,
    limit: usize,
}

impl Default for TerrainCache {
    fn default() -> Self {
        Self::with_limit(MAX_GENERATED_TERRAIN_CACHE_BYTES)
    }
}

impl TerrainCache {
    fn with_limit(limit: usize) -> Self {
        Self {
            entries: BTreeMap::new(),
            resident_bytes: 0,
            charged: 0,
            clock: 0,
            limit,
        }
    }

    pub(crate) fn lookup(&mut self, key: &Key) -> Option<Payload> {
        let last_used = self.next_clock();
        let entry = self.entries.get_mut(key)?;
        entry.last_used = last_used;
        Some(entry.chunk.clone())
    }

    pub fn insert(&mut self, key: Key, chunk: CompactChunk) {
        self.store(key, Payload::new(chunk));
    }

    pub(crate) fn store(&mut self, key: Key, chunk: Payload) {
        let overhead = key.content_hash.capacity()
            + size_of::<Key>()
            + size_of::<Entry>()
            + 4 * size_of::<usize>();
        let resident_bytes = overhead + chunk.bytes();
        let charge = overhead + chunk.charge();
        if charge > self.limit {
            return;
        }
        self.clock = self.next_clock();
        if let Some(previous) = self.entries.remove(&key) {
            self.charged -= previous.charge;
            self.resident_bytes -= previous.resident_bytes;
        }
        self.charged += charge;
        self.resident_bytes += resident_bytes;
        self.entries.insert(
            key,
            Entry {
                chunk,
                charge,
                resident_bytes,
                last_used: self.clock,
            },
        );
        while self.charged > self.limit {
            let Some(key) = self
                .entries
                .iter()
                .min_by_key(|(key, entry)| (entry.last_used, *key))
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            if let Some(entry) = self.entries.remove(&key) {
                self.charged -= entry.charge;
                self.resident_bytes -= entry.resident_bytes;
            }
        }
    }

    pub fn usage(&self) -> Usage {
        Usage {
            entries: self.entries.len(),
            resident_bytes: self.resident_bytes,
            limit_bytes: self.limit,
        }
    }

    fn next_clock(&mut self) -> u64 {
        self.clock = self.clock.saturating_add(1);
        self.clock
    }
}

#[path = "terrain_cache/tests.rs"]
#[cfg(test)]
mod tests;
