use super::*;

impl TerrainCache {
    fn get(&mut self, key: &Key) -> Option<CompactChunk> {
        self.lookup(key)?.expand()
    }
}

fn retained_bytes(cache: &TerrainCache) -> usize {
    cache
        .entries
        .iter()
        .map(|(key, entry)| {
            key.content_hash.capacity()
                + entry.chunk.bytes()
                + std::mem::size_of::<Key>()
                + std::mem::size_of::<Entry>()
        })
        .sum()
}

fn key(id: &str) -> Key {
    Key {
        content_hash: id.to_owned(),
        x: 0,
        y: 0,
    }
}

fn chunk(bytes: usize) -> CompactChunk {
    CompactChunk {
        x: 0,
        y: 0,
        payload_hex: "00".repeat(bytes),
    }
}

fn retained_cost(id: &str, bytes: usize) -> usize {
    id.len() + bytes * 2 + size_of::<Key>() + size_of::<Entry>() + 4 * size_of::<usize>()
}

#[test]
fn large_chunks_round_trip_and_keep_the_same_uncompressed_lru_budget() {
    let mut terrain = chunk(32_768);
    terrain.x = 2;
    terrain.y = -7;
    let budget = retained_cost("first", terrain.payload_hex.len() / 2);
    let mut cache = TerrainCache::with_limit(budget);
    cache.insert(key("first"), terrain.clone());
    assert_eq!(cache.charged, budget);
    assert!(cache.usage().resident_bytes < budget / 4);
    let held = cache.lookup(&key("first")).unwrap();
    cache.insert(key("other"), terrain.clone());
    assert_eq!(cache.usage().entries, 1);
    assert!(cache.get(&key("first")).is_none());
    assert_eq!(held.expand().unwrap(), terrain);
    assert_eq!(cache.get(&key("other")).unwrap(), terrain);
    assert_eq!(
        cache.usage().resident_bytes,
        retained_bytes(&cache) + 4 * size_of::<usize>()
    );
}
