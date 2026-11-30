//! Dense `EntityId -> unit slot` index. Entity ids are allocated sequentially,
//! so a flat vector replaces the ordered map on the per-mover hot path.
use super::{
    BTreeSet, ChunkCoord, GameQueryStats, GameUnit, GameWorld, SPATIAL_CHUNK_TILES, TileRect,
    WorldRect,
};
use aoe_core::EntityId;
use std::ops::Index;

mod chunk_buckets;
mod id_set;
pub(crate) mod presence;
pub(crate) use chunk_buckets::ChunkBuckets;
pub(crate) use id_set::IdSet;
pub(crate) use presence::ChunkPresence;

const VACANT: usize = usize::MAX;

#[derive(Clone, Debug, Default)]
pub(crate) struct UnitIndex {
    slots: Vec<usize>,
}

impl UnitIndex {
    pub(crate) const fn new() -> Self {
        Self { slots: Vec::new() }
    }

    pub(crate) fn get(&self, id: &EntityId) -> Option<&usize> {
        self.slots
            .get(id.0 as usize)
            .filter(|slot| **slot != VACANT)
    }

    pub(crate) fn contains_key(&self, id: &EntityId) -> bool {
        self.get(id).is_some()
    }

    pub(crate) fn insert(&mut self, id: EntityId, slot: usize) {
        let at = id.0 as usize;
        if at >= self.slots.len() {
            self.slots.resize(at + 1, VACANT);
        }
        self.slots[at] = slot;
    }

    pub(crate) fn remove(&mut self, id: &EntityId) -> Option<usize> {
        let slot = self.slots.get_mut(id.0 as usize)?;
        (*slot != VACANT).then(|| std::mem::replace(slot, VACANT))
    }
}

impl Index<&EntityId> for UnitIndex {
    type Output = usize;

    fn index(&self, id: &EntityId) -> &usize {
        // A vacant slot holds `usize::MAX`, which fails the caller's own bounds check.
        &self.slots[id.0 as usize]
    }
}

impl GameWorld {
    pub fn query(&self, rect: TileRect) -> (Vec<GameUnit>, GameQueryStats) {
        let mut stats = GameQueryStats::default();
        if !rect.valid(self.config.width_tiles, self.config.height_tiles) {
            return (Vec::new(), stats);
        }
        let Ok(world_rect) = WorldRect::from_tiles(rect) else {
            return (Vec::new(), stats);
        };
        let first_x = rect.min.x.div_euclid(SPATIAL_CHUNK_TILES);
        let last_x = (rect.max.x - 1).div_euclid(SPATIAL_CHUNK_TILES);
        let first_y = rect.min.y.div_euclid(SPATIAL_CHUNK_TILES);
        let last_y = (rect.max.y - 1).div_euclid(SPATIAL_CHUNK_TILES);
        let mut candidates = BTreeSet::new();
        for y in first_y..=last_y {
            for x in first_x..=last_x {
                stats.visited_chunks += 1;
                if let Some(bucket) = self.chunks.get(&ChunkCoord { x, y }) {
                    stats.candidate_units += bucket.len() as u32;
                    candidates.extend(bucket.iter().copied());
                }
            }
        }
        let result = candidates
            .into_iter()
            .filter_map(|id| self.unit(id))
            .filter(|unit| !self.embarked(unit.id))
            .filter(|unit| world_rect.contains(unit.position))
            .collect::<Vec<_>>();
        stats.returned_units = result.len() as u32;
        (result, stats)
    }
}
