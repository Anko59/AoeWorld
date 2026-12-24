//! A local view over immutable source terrain. Compose in source coordinates
//! (including the halo outside the cut), then rebase positions and node IDs.
use super::*;
use crate::CHUNK_TILES;
use aoe_core::TileRect;

#[derive(Debug)]
pub(in crate::terrain) struct Cut {
    pub source: MapChunkGenerator,
    rect: TileRect,
}

impl MapChunkGenerator {
    pub fn cut(&self, rect: TileRect) -> Result<Self, EnvironmentPageError> {
        if self.cut.is_some() || !rect.valid(self.width_tiles, self.width_tiles) {
            return Err(EnvironmentPageError::Invalid);
        }
        // Navigation indexes a square of chunks. Outside the rectangle there
        // are no cells, even in the final partially occupied chunk.
        let mut local = Self::new(
            self.geography_key,
            self.procedural_seed,
            rect.width().max(rect.height()),
        );
        local.cut = Some(Arc::new(Cut {
            source: self.clone(),
            rect,
        }));
        Ok(local)
    }

    /// Whether `tile` lies in this map's square but beside the part it was
    /// cut to: a part that is not square leaves a strip without any ground.
    pub fn beside_the_part(&self, tile: TileCoord) -> bool {
        let square = TileRect::from_xywh(0, 0, self.width_tiles, self.width_tiles);
        let cut = self.cut.as_ref();
        square.contains(tile) && cut.is_some_and(|cut| cut.global(tile).is_none())
    }
}

impl Cut {
    pub fn global(&self, p: TileCoord) -> Option<TileCoord> {
        (p.x >= 0 && p.y >= 0 && p.x < self.rect.width() && p.y < self.rect.height())
            .then(|| TileCoord::new(p.x + self.rect.min.x, p.y + self.rect.min.y))
    }

    fn local(&self, p: TileCoord) -> TileCoord {
        TileCoord::new(p.x - self.rect.min.x, p.y - self.rect.min.y)
    }

    pub fn node(&self, mut node: ResourceNode) -> ResourceNode {
        node.tile = self.local(node.tile);
        node.id = resource_id(node.tile, (node.id & 1) as u8);
        node
    }

    pub fn point(&self, mut point: LandscapePoint) -> LandscapePoint {
        point.tile.tile = self.local(point.tile.tile);
        if let Some(resource) = &mut point.resource {
            resource.node = self.node(resource.node);
        }
        if let Some(decoration) = &mut point.decoration {
            decoration.tile = self.local(decoration.tile);
        }
        point
    }

    // Composition reads a halo in the source. Keep its default inputs
    // outside the cut so callers can index a rectangle-sized policy grid.
    pub(in crate::terrain) fn reservations(
        &self,
        p: TileCoord,
        reserved_at: &dyn Fn(TileCoord) -> Reservations,
    ) -> Reservations {
        if self.rect.contains(p) {
            reserved_at(self.local(p))
        } else {
            self.source.landscape_reservations_at(p)
        }
    }

    pub(in crate::terrain) fn evaluate(
        &self,
        x: i32,
        y: i32,
        policy_at: &dyn Fn(TileCoord, Tile) -> LandscapePolicy,
        reserved_at: &dyn Fn(TileCoord) -> Reservations,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<LandscapeChunk>, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        let chunk = self.chunk(x, y, |cx, cy| {
            self.source
                .evaluate_landscape_chunk_with_cancel(
                    cx,
                    cy,
                    &|p, t| {
                        if self.rect.contains(p) {
                            policy_at(self.local(p), t)
                        } else {
                            default_policy(p, t)
                        }
                    },
                    &|p| self.reservations(p, reserved_at),
                    cancelled,
                )?
                .ok_or(EnvironmentPageError::Invalid)
        })?;
        Ok((!chunk.tiles.is_empty()).then_some(chunk))
    }

    pub(in crate::terrain) fn chunk(
        &self,
        x: i32,
        y: i32,
        compose: impl Fn(i32, i32) -> Result<LandscapeChunk, EnvironmentPageError>,
    ) -> Result<LandscapeChunk, EnvironmentPageError> {
        let mut result = LandscapeChunk {
            x,
            y,
            tiles: vec![],
            resources: vec![],
            decorations: vec![],
        };
        let Some(min) = self.global(TileCoord::new(
            x.saturating_mul(CHUNK_TILES),
            y.saturating_mul(CHUNK_TILES),
        )) else {
            return Ok(result);
        };
        let max = TileCoord::new(
            (min.x + CHUNK_TILES).min(self.rect.max.x),
            (min.y + CHUNK_TILES).min(self.rect.max.y),
        );
        let bounds = TileRect::new(min, max);
        for cy in min.y / CHUNK_TILES..=(max.y - 1) / CHUNK_TILES {
            for cx in min.x / CHUNK_TILES..=(max.x - 1) / CHUNK_TILES {
                let scene = compose(cx, cy)?;
                for mut tile in scene.tiles.into_iter().filter(|t| bounds.contains(t.tile)) {
                    tile.tile = self.local(tile.tile);
                    result.tiles.push(tile);
                }
                for mut resource in scene
                    .resources
                    .into_iter()
                    .filter(|r| bounds.contains(r.node.tile))
                {
                    resource.node = self.node(resource.node);
                    result.resources.push(resource);
                }
                for mut decoration in scene
                    .decorations
                    .into_iter()
                    .filter(|d| bounds.contains(d.tile))
                {
                    decoration.tile = self.local(decoration.tile);
                    result.decorations.push(decoration);
                }
            }
        }
        result.tiles.sort_by_key(|t| (t.tile.y, t.tile.x));
        result.resources.sort_by_key(|r| r.node.id);
        result.decorations.sort_by_key(|d| (d.tile.y, d.tile.x));
        Ok(result)
    }
}
