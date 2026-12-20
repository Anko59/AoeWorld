//! Reuse bulk region geometry across overlapping fields.
use super::{ZoneCache, field::Field, pages};
use crate::{GameWorld, Terrain};
use aoe_core::{TileCoord, TileRect};
use aoe_map::{CHUNK_TILES, MapRegionGround};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

const CHUNK_AREA: usize = (CHUNK_TILES * CHUNK_TILES) as usize;
const TERRAIN_CACHE_CHUNKS: usize = 4096;
type Key = (i32, i32);
type Steps = [Option<u8>; CHUNK_AREA];

#[derive(Debug)]
pub(super) struct Ground {
    chunks: BTreeMap<Key, (u64, Arc<Steps>)>,
    order: VecDeque<Key>,
    retained_chunks: usize,
}

impl Default for Ground {
    fn default() -> Self {
        Self {
            chunks: BTreeMap::new(),
            order: VecDeque::new(),
            retained_chunks: TERRAIN_CACHE_CHUNKS,
        }
    }
}

impl ZoneCache {
    pub(super) fn ground_chunk(
        &self,
        region: &MapRegionGround<'_>,
        key: Key,
        size: (i32, i32),
    ) -> Arc<Steps> {
        let (x, y) = (key.0 * CHUNK_TILES, key.1 * CHUNK_TILES);
        let halo = TileRect::from_xywh(x - 1, y - 1, CHUNK_TILES + 2, CHUNK_TILES + 2);
        let revision = self.bridge_revision(halo);
        let mut ground = self
            .ground
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some((previous, steps)) = ground.chunks.get(&key)
            && *previous == revision
        {
            return steps.clone();
        }
        let steps = Arc::new(region.territory_chunk(key, size));
        if region.error().is_some() {
            return steps;
        }
        ground.store(key, revision, steps.clone());
        steps
    }

    #[cfg(test)]
    fn retained_ground_keys(&self) -> BTreeSet<Key> {
        self.ground
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .chunks
            .keys()
            .copied()
            .collect()
    }

    /// The chunks that are not yet retained, among `keys`.
    fn missing_ground(&self, keys: &BTreeSet<Key>) -> Vec<Key> {
        let ground = self
            .ground
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        keys.iter()
            .copied()
            .filter(|key| {
                let halo = TileRect::from_xywh(
                    key.0 * CHUNK_TILES - 1,
                    key.1 * CHUNK_TILES - 1,
                    CHUNK_TILES + 2,
                    CHUNK_TILES + 2,
                );
                ground
                    .chunks
                    .get(key)
                    .is_none_or(|(revision, _)| *revision != self.bridge_revision(halo))
            })
            .take(ground.retained_chunks)
            .collect()
    }

    fn store_ground(&self, chunks: Vec<(Key, Arc<Steps>)>) {
        let mut ground = self
            .ground
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        for (key, steps) in chunks {
            let (x, y) = (key.0 * CHUNK_TILES, key.1 * CHUNK_TILES);
            let halo = TileRect::from_xywh(x - 1, y - 1, CHUNK_TILES + 2, CHUNK_TILES + 2);
            ground.store(key, self.bridge_revision(halo), steps);
        }
    }
}

impl Ground {
    fn store(&mut self, key: Key, revision: u64, steps: Arc<Steps>) {
        if !self.chunks.contains_key(&key) {
            if self.chunks.len() == self.retained_chunks
                && let Some(old) = self.order.pop_front()
            {
                self.chunks.remove(&old);
            }
            self.order.push_back(key);
        }
        self.chunks.insert(key, (revision, steps));
    }
}

impl GameWorld {
    /// How many retained chunks lie inside some office's box. The route
    /// scheduler's guides sample their own chunks wherever a unit walks, so
    /// only the chunks of the zones' boxes say whether a zone sampled again.
    #[cfg(test)]
    pub(crate) fn retained_zone_ground_chunks(&self) -> usize {
        let cache = &self.economy.walking;
        let zones = cache
            .stewards
            .source_rects()
            .chain(cache.vassals.source_rects())
            .flat_map(|origin| pages(Field::bounds(self, origin), CHUNK_TILES))
            .collect::<BTreeSet<Key>>();
        cache.retained_ground_keys().intersection(&zones).count()
    }

    /// A load starts with no terrain steps retained, and the first look of
    /// every Steward and Vassal zone would sample its whole box on its own
    /// tick (#1849: 98% of the first minute's surplus). The chunks the
    /// restored zones will read are sampled once here instead, in parallel:
    /// each is a pure function of its key and the bridges, so the result is
    /// the same at any worker count.
    pub(in crate::game_world) fn warm_walking_ground(&self) {
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return;
        };
        let cache = &self.economy.walking;
        let keys: BTreeSet<Key> = cache
            .stewards
            .source_rects()
            .chain(cache.vassals.source_rects())
            .flat_map(|origin| pages(Field::bounds(self, origin), CHUNK_TILES))
            .collect();
        let size = (self.config.width_tiles, self.config.height_tiles);
        let sampled = in_parallel(cache.missing_ground(&keys), |key| {
            let region = MapRegionGround::new(generator, overlay, &|| false);
            let steps = region.territory_chunk(key, size);
            region.error().is_none().then(|| (key, Arc::new(steps)))
        });
        cache.store_ground(sampled);
    }
}

/// `sample` of every key, in key order: the same at any worker count.
#[cfg(not(target_arch = "wasm32"))]
fn in_parallel<T: Send>(keys: Vec<Key>, sample: impl Fn(Key) -> Option<T> + Send + Sync) -> Vec<T> {
    use rayon::prelude::*;
    keys.into_par_iter().filter_map(sample).collect()
}

#[cfg(target_arch = "wasm32")]
fn in_parallel<T>(keys: Vec<Key>, sample: impl Fn(Key) -> Option<T>) -> Vec<T> {
    keys.into_iter().filter_map(sample).collect()
}

pub(super) fn chunk_index(tile: TileCoord) -> usize {
    (tile.y.rem_euclid(CHUNK_TILES) * CHUNK_TILES + tile.x.rem_euclid(CHUNK_TILES)) as usize
}
