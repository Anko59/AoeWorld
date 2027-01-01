//! Authoritative composed-landscape dispatch. Reservations are procedural
//! geometry, not proof that source water/cliffs admit an exit; no bridges are
//! synthesized.
pub(super) mod cut;
use super::*;
use crate::landscape_ecology::Reservations;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LandscapePoint {
    pub tile: LandscapeTile,
    pub historical_land_use: crate::historical_parcels::LandUse,
    pub resource: Option<LandscapeResource>,
    pub decoration: Option<LandscapeDecoration>,
}

#[derive(Clone, Copy)]
pub(super) enum RockQuery {
    /// Resolve the footprint at a single point.
    Point,
    /// Anchor and coverage flags already collected for the chunk.
    Chunk((bool, bool)),
    /// Omit both rock coverage and the mesh for a strategic raster.
    Raster,
}

/// What a strategic raster reads of one composed tile. It omits both
/// passability and the corner mesh, including the faces of loose rocks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RasterSurface {
    /// An exposed ledge. Submerged slopes keep their water colour.
    pub cliff: bool,
    pub water: WaterKind,
    pub water_provenance: Provenance,
    pub historical_land_use: crate::historical_parcels::LandUse,
    pub canopy_strength: u16,
    pub material: GroundMaterial,
    /// Ecology of the tile: dry palettes draw grass as dry grass.
    pub palette: EcologicalPalette,
    pub geographic_height_centimeters: i32,
}

impl From<&LandscapePoint> for RasterSurface {
    fn from(point: &LandscapePoint) -> Self {
        let terrain = &point.tile.terrain;
        Self {
            cliff: terrain.water == WaterKind::None && terrain.surface.is_cliff(),
            water: terrain.water,
            water_provenance: terrain.water_provenance,
            historical_land_use: point.historical_land_use,
            canopy_strength: point.tile.appearance.canopy_strength,
            material: terrain.material,
            palette: point.tile.appearance.palette,
            geographic_height_centimeters: terrain.geographic_height_centimeters,
        }
    }
}

impl MapChunkGenerator {
    /// Undecorated terrain for source constraints and placement.
    /// Walk queries use composed terrain, including loose rock footprints.
    pub(super) fn base_physical_tile_with_cancel(
        &self,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<Tile>, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        if tile.x < 0 || tile.y < 0 || tile.x >= self.width_tiles || tile.y >= self.width_tiles {
            return Ok(None);
        }
        if let Ok(memo) = self.derived.point.lock()
            && let Some(base) = memo.get_base(tile)
        {
            return Ok(base);
        }
        self.count_composition();
        let base = if self.provider.is_some() {
            provider::sample_base_tile(self, tile, cancelled).map(Some)?
        } else {
            Some(self.sample_base_tile(tile))
        };
        if let Ok(mut memo) = self.derived.point.lock() {
            memo.insert_base(tile, base);
        }
        Ok(base)
    }

    /// Shaped physical water kind without elevation, biome or composition;
    /// `None` outside the map.
    pub(super) fn base_water_with_cancel(
        &self,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<WaterKind>, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        if tile.x < 0 || tile.y < 0 || tile.x >= self.width_tiles || tile.y >= self.width_tiles {
            return Ok(None);
        }
        if self
            .cut
            .as_ref()
            .is_some_and(|cut| cut.global(tile).is_none())
        {
            return Ok(None);
        }
        // A prepared package keeps every tile's water: no page is read.
        if let Some(kind) = self.static_water(tile) {
            return Ok(Some(kind));
        }
        if let Some(cut) = &self.cut {
            let Some(global) = cut.global(tile) else {
                return Ok(None);
            };
            return cut.source.water_at_with_cancel(global, cancelled);
        }
        if self.provider.is_some() {
            if let Some(kind) = self
                .river_queries
                .lock()
                .map_err(|_| EnvironmentPageError::Unavailable)?
                .water(tile)
            {
                return Ok(Some(kind));
            }
            self.count_composition();
            let kind = provider::water::water_kind(self, tile, cancelled)?;
            self.river_queries
                .lock()
                .map_err(|_| EnvironmentPageError::Unavailable)?
                .insert_water(tile, kind);
            Ok(Some(kind))
        } else {
            self.count_composition();
            Ok(Some(self.dense_water(tile).0))
        }
    }

    /// Conservative reach test: `false` proves that no tile within `radius`
    /// tiles is water, without sampling those tiles.
    pub(super) fn water_possible_near(
        &self,
        tile: TileCoord,
        radius: i32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        if self.cut.is_some() {
            return Ok(true);
        }
        if self.provider.is_some() {
            provider::water::water_near(self, tile, radius, cancelled)
        } else {
            Ok(self.dense_water_near(tile, radius))
        }
    }

    /// Conservative depth test: `true` proves that every tile within
    /// `radius` tiles is lake or ocean water, without sampling those tiles.
    pub fn open_water_certain_near(
        &self,
        tile: TileCoord,
        radius: i32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        let inside = |value: i32| value >= radius && value < self.width_tiles - radius;
        if !inside(tile.x) || !inside(tile.y) {
            return Ok(false);
        }
        if self.cut.is_some() {
            return Ok(false);
        }
        if self.provider.is_some() {
            provider::water::open_water_near(self, tile, radius, cancelled)
        } else {
            Ok(self.dense_open_water_near(tile, radius))
        }
    }

    /// Terrain and immutable node from one composition. Failed queries are
    /// returned directly and never cached here.
    pub fn tile_and_node_with_cancel(
        &self,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<(Tile, Option<ResourceNode>)>, EnvironmentPageError> {
        self.memoized_point(tile, cancelled)
    }

    /// The same physical water kind as a composed tile, without elevation,
    /// biome, resource or appearance work. Mutable blockers remain a caller
    /// concern; failed source reads propagate and are never memoized as land.
    pub fn water_at_with_cancel(
        &self,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<WaterKind>, EnvironmentPageError> {
        self.base_water_with_cancel(tile, cancelled)
    }

    /// Whether a tile is shallows: shallow water, or a ford (river water a
    /// unit can wade). Equal to `material == Ford || water == Shallow` on the
    /// composed tile, which marks a river tile passable exactly when it is a
    /// ford; the answer comes from the walk data (a prepared map's snapshot)
    /// and the physical water kind, so no tile is composed.
    pub fn shallows_at_with_cancel(
        &self,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        // The water reach test alone costs tens of thousands of
        // instructions, and placement asks for every footprint tile again
        // on every slot it tries: keep each answer with the generator.
        if let Ok(memo) = self.derived.point.lock()
            && let Some(shallow) = memo.get_shallows(tile)
        {
            return Ok(shallow);
        }
        // With a prepared package the water kind is a lookup, so the coarse
        // reach test (which reads river pages) is skipped.
        let shallow = (self.has_static_navigation()
            || self.water_possible_near(tile, 0, cancelled)?)
            && match self.water_at_with_cancel(tile, cancelled)? {
                Some(WaterKind::Shallow) => true,
                Some(WaterKind::River) => self
                    .walk_at_with_cancel(tile, cancelled)?
                    .is_some_and(|cell| cell.passable),
                _ => false,
            };
        if let Ok(mut memo) = self.derived.point.lock() {
            memo.insert_shallows(tile, shallow);
        }
        Ok(shallow)
    }

    /// The terrain and resource of one tile, memoized per generator. A hit
    /// still honours cancellation first; errors are never stored.
    pub(super) fn memoized_point(
        &self,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<(Tile, Option<ResourceNode>)>, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        if let Some(point) = self.resident_point(tile) {
            return Ok(point);
        }
        if let Ok(memo) = self.derived.point.lock()
            && let Some(point) = memo.get(tile)
        {
            return Ok(point);
        }
        let _span = self.measure_navigation(crate::NavigationPhase::TerrainPoint);
        self.count_composition();
        let point = self
            .evaluate_default_point::<false, true>(tile, cancelled)?
            .map(|point| {
                (
                    point.tile.terrain,
                    point.resource.map(|resource| resource.node),
                )
            });
        if let Ok(mut memo) = self.derived.point.lock() {
            memo.insert(tile, point);
        }
        Ok(point)
    }

    /// One bounded shared source evaluation; trees/resources and terrain are the
    /// same objects returned by the typed chunk path. All page errors propagate.
    pub fn landscape_point_with_cancel(
        &self,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<LandscapePoint>, EnvironmentPageError> {
        self.evaluate_default_point::<false, false>(tile, cancelled)
    }

    /// The exact composed land surface, loose rocks included, without resource or
    /// dressing objects; gameplay keeps the complete point query. Strategic
    /// rasters read `raster_surface_with_cancel` and tests compare it with this
    /// one. Shared exclusions still determine canopy.
    pub fn landscape_surface_with_cancel(
        &self,
        position: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<LandscapePoint>, EnvironmentPageError> {
        self.evaluate_default_point::<true, true>(position, cancelled)
    }

    pub(in crate::terrain) fn evaluate_default_point<
        const SURFACE_ONLY: bool,
        const PHYSICAL: bool,
    >(
        &self,
        position: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<LandscapePoint>, EnvironmentPageError> {
        self.evaluate_point_with_rocks::<SURFACE_ONLY, PHYSICAL>(
            position,
            RockQuery::Point,
            cancelled,
        )
    }

    /// The raster's projection of [`Self::landscape_surface_with_cancel`]: the
    /// same composition, told that no rock covers the tile instead of looking
    /// for one around nine tiles. Water, its provenance and the height come
    /// from the base tile, canopy and land use from the landscape sample, and
    /// the material is final before the composer asks for rocks.
    pub fn raster_surface_with_cancel(
        &self,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<RasterSurface>, EnvironmentPageError> {
        Ok(self
            .evaluate_point_with_rocks::<true, true>(tile, RockQuery::Raster, cancelled)?
            .map(|point| RasterSurface::from(&point)))
    }

    /// Shared start reservations: the starting glade always clears canopy,
    /// floor, trees and dressing; its connectors are corridors cleared only
    /// inside large forests. Resource approaches are added by the composer,
    /// from base terrain only. Actual physical exits remain subject to source
    /// passability and require geographic qualification.
    pub fn landscape_reservations_at(&self, tile: TileCoord) -> Reservations {
        if let Some(cut) = &self.cut {
            return cut
                .global(tile)
                .map(|p| cut.source.landscape_reservations_at(p))
                .unwrap_or_default();
        }
        Reservations {
            route: landscape::starting_connector_contains(self, tile),
            start: landscape::starting_glade(self, tile),
            resource_approach: false,
            shore: false,
        }
    }

    pub fn landscape_chunk_with_cancel(
        &self,
        x: i32,
        y: i32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<LandscapeChunk, EnvironmentPageError> {
        self.compose_chunk::<false>(x, y, cancelled)
    }

    /// Tiles and resources of [`Self::landscape_chunk_with_cancel`] without
    /// decorations, for consumers of the physical projection only.
    pub(crate) fn physical_chunk_with_cancel(
        &self,
        x: i32,
        y: i32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<LandscapeChunk, EnvironmentPageError> {
        self.compose_chunk::<true>(x, y, cancelled)
    }

    fn compose_chunk<const PHYSICAL: bool>(
        &self,
        x: i32,
        y: i32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<LandscapeChunk, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        if let Some(cut) = &self.cut {
            return cut.chunk(x, y, |cx, cy| {
                cut.source.compose_chunk::<PHYSICAL>(cx, cy, cancelled)
            });
        }
        let reserved = |position| self.landscape_reservations_at(position);
        Ok(if PHYSICAL {
            self.evaluate_physical_chunk_with_cancel(x, y, &default_policy, &reserved, cancelled)?
        } else {
            self.evaluate_landscape_chunk_with_cancel(x, y, &default_policy, &reserved, cancelled)?
        }
        .unwrap_or_else(|| LandscapeChunk {
            x,
            y,
            tiles: Vec::new(),
            resources: Vec::new(),
            decorations: Vec::new(),
        }))
    }
}

/// Forest amount follows the source signal; support is full below the treeline.
pub(in crate::terrain) fn default_policy(_: TileCoord, _: Tile) -> LandscapePolicy {
    LandscapePolicy {
        wildness_per_thousand: None,
        support_per_thousand: 1000,
    }
}

#[cfg(test)]
mod tests;
