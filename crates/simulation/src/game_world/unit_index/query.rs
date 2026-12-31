//! Local queries share the unit buckets maintained by placement and movement.
use crate::{GameQueryStats, GameUnit, GameWorld};
use aoe_core::{ChunkCoord, EntityId, SPATIAL_CHUNK_TILES, TileCoord, TileRect, WorldRect};
use std::collections::BTreeSet;

impl GameWorld {
    /// Nobody stands outside the map, so a search that leaves it is cut at the edge. Callers look
    /// around a camera or a building and need not know how near the edge it is (#2901).
    fn cut_to_map(&self, rect: TileRect) -> TileRect {
        let (width, height) = (self.config.width_tiles, self.config.height_tiles);
        let cut = |t: TileCoord| TileCoord::new(t.x.clamp(0, width), t.y.clamp(0, height));
        TileRect::new(cut(rect.min), cut(rect.max))
    }

    /// Upper bound for the size of `query(rect).0`, without copying units,
    /// filtering partial chunks or ordering the result.
    pub fn query_candidate_count(&self, rect: TileRect) -> usize {
        let mut count = 0;
        self.visit_buckets(self.cut_to_map(rect), |bucket| count += bucket.len());
        count
    }

    pub fn query(&self, rect: TileRect) -> (Vec<GameUnit>, GameQueryStats) {
        let rect = self.cut_to_map(rect);
        let mut candidates = BTreeSet::new();
        let mut stats =
            self.visit_buckets(rect, |bucket| candidates.extend(bucket.iter().copied()));
        let Ok(bounds) = WorldRect::from_tiles(rect) else {
            return (Vec::new(), stats);
        };
        let units: Vec<_> = candidates
            .into_iter()
            .filter_map(|id| self.unit_in_rect(id, bounds).copied())
            .collect();
        stats.returned_units = units.len() as u32;
        (units, stats)
    }

    /// The units that take up room and can be acted on: a deserter is neither,
    /// though `query` still shows him to who watches.
    pub(in crate::game_world) fn query_standing(
        &self,
        rect: TileRect,
    ) -> (Vec<GameUnit>, GameQueryStats) {
        let (mut units, stats) = self.query(rect);
        units.retain(|unit| !self.is_deserter(unit.id));
        (units, stats)
    }

    /// Commutative reductions can visit each unique bucket member directly.
    pub(in crate::game_world) fn visit_units_in_rect(
        &self,
        rect: TileRect,
        mut visit: impl FnMut(&GameUnit),
    ) {
        let rect = self.cut_to_map(rect);
        let Ok(bounds) = WorldRect::from_tiles(rect) else {
            return;
        };
        self.visit_buckets(rect, |bucket| {
            for &id in bucket {
                if let Some(unit) = self.unit_in_rect(id, bounds)
                    && !self.is_deserter(id)
                {
                    visit(unit);
                }
            }
        });
    }

    /// True when a unit that is not embarked stands on `rect`.
    pub(in crate::game_world) fn any_unit_in_rect(&self, rect: TileRect) -> bool {
        let mut found = false;
        self.visit_units_in_rect(rect, |_| found = true);
        found
    }

    fn unit_in_rect(&self, id: EntityId, bounds: WorldRect) -> Option<&GameUnit> {
        let unit = &self.units[*self.lookup.get(&id)?].state;
        (!self.embarked(id) && bounds.contains(unit.position)).then_some(unit)
    }

    fn visit_buckets(&self, rect: TileRect, mut visit: impl FnMut(&[EntityId])) -> GameQueryStats {
        let mut stats = GameQueryStats::default();
        if !rect.valid(self.config.width_tiles, self.config.height_tiles) {
            return stats;
        }
        let first_x = rect.min.x.div_euclid(SPATIAL_CHUNK_TILES);
        let last_x = (rect.max.x - 1).div_euclid(SPATIAL_CHUNK_TILES);
        let first_y = rect.min.y.div_euclid(SPATIAL_CHUNK_TILES);
        let last_y = (rect.max.y - 1).div_euclid(SPATIAL_CHUNK_TILES);
        for y in first_y..=last_y {
            for x in first_x..=last_x {
                stats.visited_chunks += 1;
                if let Some(bucket) = self.chunks.get(&ChunkCoord { x, y }) {
                    stats.candidate_units += bucket.len() as u32;
                    visit(bucket);
                }
            }
        }
        stats
    }
}
