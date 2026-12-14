//! The province clip of a Steward domain.
use super::*;

impl TerrainKey {
    /// A Steward's domain stops at the border of the province its Town Center
    /// stands in (docs/hierarchy/spec.md, section 2): the tiles of any other
    /// province are barriers. Tiles in no province (water, bridges) stay as
    /// they are. Without an atlas nothing is clipped.
    pub(in crate::game_world::economy::land::walking) fn within_province(
        mut self,
        world: &GameWorld,
    ) -> Self {
        let provinces = &world.economy.provinces;
        let Some(own) = provinces.at(self.origin.min) else {
            return self;
        };
        let (origin, bounds) = (self.origin, self.bounds);
        for (x, y) in pages(bounds, CHUNK_TILES) {
            // A chunk whose runs all belong to this province has no border.
            if provinces.in_chunk(x, y).all(|id| id == own) {
                continue;
            }
            let chunk =
                TileRect::from_xywh(x * CHUNK_TILES, y * CHUNK_TILES, CHUNK_TILES, CHUNK_TILES);
            let area = TileRect::new(
                TileCoord::new(bounds.min.x.max(chunk.min.x), bounds.min.y.max(chunk.min.y)),
                TileCoord::new(bounds.max.x.min(chunk.max.x), bounds.max.y.min(chunk.max.y)),
            );
            for tile in tiles(area) {
                if !origin.contains(tile) && provinces.at(tile).is_some_and(|id| id != own) {
                    self.insert_barrier(tile);
                }
            }
        }
        self
    }
}
