//! Bounded composed scene generation: the only chunk/point composition path.
use super::*;
use crate::terrain::landscape_dispatch::RockQuery;
#[path = "chunks/surface.rs"]
mod surface;
use crate::terrain::{resource_id, resources, unsigned_noise};
use surface::{appearance, material, soft_ground};
#[path = "chunks/composition.rs"]
mod composition;
#[path = "chunks/dressing.rs"]
mod dressing;
use composition::Composition;
#[path = "chunks/memo.rs"]
mod memo;
#[path = "chunks/starting.rs"]
mod starting;
use crate::{
    Biome, CHUNK_TILES, DecorationFamily, EcologicalPalette, GroundMaterial, LandscapeAppearance,
    LandscapeChunk, LandscapeDecoration, LandscapeResource, LandscapeTile, NativeExposure,
    NativeHeightBand, ObjectKind, ResourceKind, ResourceNode, ResourceVisualFamily, SurfaceKind,
};

type SharedTables = memo::Tables<{ memo::SHARED_SLOTS }, { memo::SHARED_SLOTS }>;

thread_local! {
    /// The default-policy point tables of this thread's latest generator.
    static SHARED_POINTS: std::cell::RefCell<Option<(u64, Box<SharedTables>)>> =
        const { std::cell::RefCell::new(None) };
}

impl MapChunkGenerator {
    /// Assemble an explicit candidate from source/base terrain. Policies and
    /// reservations must be stable world-coordinate functions, including across
    /// neighboring chunks. Resource approaches are included in the SAME mask
    /// before singleton filtering, never removed only from trees afterward.
    /// No gameplay, chunk cache, package or depletion overlay is mutated.
    pub fn evaluate_landscape_chunk_with_cancel(
        &self,
        x: i32,
        y: i32,
        policy_at: &dyn Fn(TileCoord, Tile) -> LandscapePolicy,
        reserved_at: &dyn Fn(TileCoord) -> Reservations,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<LandscapeChunk>, EnvironmentPageError> {
        if let Some(cut) = &self.cut {
            return cut.evaluate(x, y, policy_at, reserved_at, cancelled);
        }
        self.evaluate_chunk::<false>(x, y, policy_at, reserved_at, cancelled)
    }

    /// The same chunk without decorations: identical tiles and resources for
    /// physical consumers (walk and gameplay chunks) that discard dressing.
    pub(in crate::terrain) fn evaluate_physical_chunk_with_cancel(
        &self,
        x: i32,
        y: i32,
        policy_at: &dyn Fn(TileCoord, Tile) -> LandscapePolicy,
        reserved_at: &dyn Fn(TileCoord) -> Reservations,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<LandscapeChunk>, EnvironmentPageError> {
        self.evaluate_chunk::<true>(x, y, policy_at, reserved_at, cancelled)
    }

    fn evaluate_chunk<const PHYSICAL: bool>(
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
        let Some(ox) = x.checked_mul(CHUNK_TILES) else {
            return Err(EnvironmentPageError::Invalid);
        };
        let Some(oy) = y.checked_mul(CHUNK_TILES) else {
            return Err(EnvironmentPageError::Invalid);
        };
        if !self.landscape_in_bounds(TileCoord::new(ox, oy)) {
            return Ok(None);
        }
        let mut chunk = LandscapeChunk {
            x,
            y,
            tiles: Vec::with_capacity(1024),
            resources: Vec::new(),
            decorations: Vec::new(),
        };
        let origin = TileCoord::new(ox, oy);
        let memo = memo::ChunkMemo::new_chunk(self, origin, cancelled);
        let composition = Composition {
            generator: self,
            memo: &memo,
            policy_at,
            reserved_at,
            cancelled,
            memoize_rocks: false,
            mountains: Default::default(),
        };
        let rocks = dressing::ChunkRocks::new(
            origin,
            self.width_tiles,
            |at| composition.rock_anchor(at),
            self.loose_rocks,
        )?;
        let rocks = rocks.with_mountains(self.width_tiles, |at| {
            Ok(self.loose_rocks && composition.mountain_anchor(at)?)
        })?;
        for ly in 0..CHUNK_TILES {
            for lx in 0..CHUNK_TILES {
                let position = TileCoord::new(
                    ox.checked_add(lx).ok_or(EnvironmentPageError::Invalid)?,
                    oy.checked_add(ly).ok_or(EnvironmentPageError::Invalid)?,
                );
                if let Some(point) = self
                    .evaluate_landscape_point_with_memo::<false, PHYSICAL, 1296, 2500>(
                        position,
                        &composition,
                        RockQuery::Chunk(rocks.at(lx, ly)),
                    )?
                {
                    chunk.tiles.push(point.tile);
                    if let Some(resource) = point.resource {
                        chunk.resources.push(resource);
                    }
                    if let Some(decoration) = point.decoration {
                        chunk.decorations.push(decoration);
                    }
                }
            }
        }
        Ok(Some(chunk))
    }

    #[cfg(test)]
    pub(in crate::terrain) fn evaluate_landscape_point_with_cancel<const PHYSICAL: bool>(
        &self,
        position: TileCoord,
        policy_at: &dyn Fn(TileCoord, Tile) -> LandscapePolicy,
        reserved_at: &dyn Fn(TileCoord) -> Reservations,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<super::LandscapePoint>, EnvironmentPageError> {
        let memo = memo::PointMemo::new(self, position, cancelled);
        let composition = Composition {
            generator: self,
            memo: &memo,
            policy_at,
            reserved_at,
            cancelled,
            memoize_rocks: false,
            mountains: Default::default(),
        };
        self.evaluate_landscape_point_with_memo::<false, PHYSICAL, 25, 361>(
            position,
            &composition,
            RockQuery::Point,
        )
    }

    /// The default-policy point, including its mesh unless sampled for the raster.
    pub(in crate::terrain) fn evaluate_point_with_rocks<
        const SURFACE_ONLY: bool,
        const PHYSICAL: bool,
    >(
        &self,
        position: TileCoord,
        rocks: RockQuery,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<super::LandscapePoint>, EnvironmentPageError> {
        if let Some(cut) = &self.cut {
            let Some(global) = cut.global(position) else {
                return Ok(None);
            };
            return Ok(cut
                .source
                .evaluate_point_with_rocks::<SURFACE_ONLY, PHYSICAL>(global, rocks, cancelled)?
                .map(|point| cut.point(point)));
        }
        let reserved_at = |at| self.landscape_reservations_at(at);
        let memoize_rocks = PHYSICAL && !SURFACE_ONLY && crate::terrain::point_memo::SLOTS > 0;
        // Native builds keep one tagged table set per thread and generator,
        // so neighbouring default points share every per-tile value. A
        // nested query on the same thread, or the browser, uses its own halo.
        if crate::terrain::point_memo::SLOTS > 0 {
            let id = self.derived.id();
            let shared = SHARED_POINTS.with(|cell| {
                let Ok(mut slot) = cell.try_borrow_mut() else {
                    return None;
                };
                if slot.as_ref().is_none_or(|(owner, _)| *owner != id) {
                    *slot = Some((id, Box::new(memo::Tables::new(self))));
                }
                let (_, tables) = slot.as_ref()?;
                let memo = memo::SharedMemo::shared(self, cancelled, tables);
                let composition = Composition {
                    generator: self,
                    memo: &memo,
                    policy_at: &crate::terrain::landscape_dispatch::default_policy,
                    reserved_at: &reserved_at,
                    cancelled,
                    memoize_rocks,
                    mountains: Default::default(),
                };
                Some(self.evaluate_landscape_point_with_memo::<
                    SURFACE_ONLY,
                    PHYSICAL,
                    { memo::SHARED_SLOTS },
                    { memo::SHARED_SLOTS },
                >(position, &composition, rocks))
            });
            if let Some(point) = shared {
                return point;
            }
        }
        let memo = memo::PointMemo::new(self, position, cancelled);
        let composition = Composition {
            generator: self,
            memo: &memo,
            policy_at: &crate::terrain::landscape_dispatch::default_policy,
            reserved_at: &reserved_at,
            cancelled,
            memoize_rocks,
            mountains: Default::default(),
        };
        self.evaluate_landscape_point_with_memo::<SURFACE_ONLY, PHYSICAL, 25, 361>(
            position,
            &composition,
            rocks,
        )
    }

    fn evaluate_landscape_point_with_memo<
        const SURFACE_ONLY: bool,
        const PHYSICAL: bool,
        const N: usize,
        const W: usize,
    >(
        &self,
        position: TileCoord,
        composition: &Composition<'_, N, W>,
        rocks: RockQuery,
    ) -> Result<Option<super::LandscapePoint>, EnvironmentPageError> {
        let memo = composition.memo;
        let cancelled = composition.cancelled;
        let Some((sample, base)) = composition.sample(position)? else {
            return Ok(None);
        };
        let appearance = appearance(base, sample.density);
        let mut terrain = base;
        let cover = memo.cover(position, base)?;
        terrain.material = material(base, appearance.floor_strength, cover);
        // Shore band: appearance on land, a shallow rim in open water. It
        // never changes water kind, passability, heights or the shaped outline.
        let shore = memo.shore(position)?;
        match shore {
            memo::Shore::None => {}
            memo::Shore::Shallow | memo::Shore::Margin => terrain.material = GroundMaterial::Shore,
            memo::Shore::Deep => terrain.material = GroundMaterial::DeepWater,
            memo::Shore::Bank if base.passable => terrain.material = GroundMaterial::Dirt,
            memo::Shore::Beach if base.passable && soft_ground(terrain.material) => {
                terrain.material = GroundMaterial::Sand;
            }
            _ => {}
        }
        if base.passable && matches!(shore, memo::Shore::None) && cover.is_none() {
            // Keep climatic cover and textured banks intact. Drawn variety
            // belongs to uncovered, unbanded land and changes no physics.
            terrain.material = variety::vary(
                variety::seed(self.geography_key, self.procedural_seed),
                position,
                terrain.material,
                appearance.height_band,
                sample.historical_land_use,
                &mut memo.corners.borrow_mut(),
            );
            terrain.material = variety::regional(
                variety::seed(self.geography_key, self.procedural_seed),
                position,
                terrain.material,
                base.biome,
                appearance.height_band,
                &mut memo.corners.borrow_mut(),
            );
        }
        let rock = if self.loose_rocks && base.passable && base.water == crate::WaterKind::None {
            let (anchor, covered) = match rocks {
                RockQuery::Chunk(flags) => flags,
                RockQuery::Point => composition.rock_coverage(position)?,
                RockQuery::Raster => (false, false),
            };
            terrain.passable = !covered;
            anchor
        } else {
            false
        };
        if !matches!(rocks, RockQuery::Raster) {
            terrain.surface = memo.mountain_surface(position, base)?;
            // A mountain stands on its slope, not on a ledge.
            if base.passable && !terrain.passable && composition.mountain_over(position)?.is_none()
            {
                memo::raise_outcrop(&mut terrain.surface, base.surface);
            }
        }
        let mut point = super::LandscapePoint {
            tile: LandscapeTile {
                tile: position,
                terrain,
                appearance,
            },
            historical_land_use: sample.historical_land_use,
            resource: None,
            decoration: None,
        };
        if SURFACE_ONLY {
            return Ok(Some(point));
        }
        let open = sample.density.opening != crate::landscape_patches::Opening::None;
        let reserved = composition.reservations(position)?;
        let node = if let Some(fish) = memo.fish(position, terrain)? {
            Some(fish)
        } else if !reserved.route && !reserved.start && !open {
            memo.resource(position, base)?.filter(|node| {
                node.object != ObjectKind::ForageBush || soft_ground(terrain.material)
            })
        } else {
            None
        };
        point.resource = if let Some(node) = node {
            Some(LandscapeResource {
                node,
                visual_family: match node.object {
                    ObjectKind::ShoreFish => ResourceVisualFamily::ShoreFish,
                    ObjectKind::DeepFish => ResourceVisualFamily::DeepFish,
                    _ => ResourceVisualFamily::Generic,
                },
            })
        } else if sample.density.tree {
            let visual_family = families::source_tree_family(
                self.geography_key,
                self.procedural_seed,
                self.source_biome_class_with_cancel(position, cancelled)?,
                families::TreeSite {
                    biome: base.biome,
                    material: material(base, 0, cover),
                    height_centimeters: base.geographic_height_centimeters,
                },
                position,
            );
            let value = unsigned_noise(self.geography_key, b"objects", position.x, position.y)
                ^ self.procedural_seed.rotate_left(17);
            Some(LandscapeResource {
                node: ResourceNode {
                    id: resource_id(position, 0),
                    tile: position,
                    kind: ResourceKind::Wood,
                    object: ObjectKind::Tree,
                    initial_amount: 100,
                    visual_variant: (value >> 8) as u8,
                },
                visual_family,
            })
        } else {
            None
        };
        if PHYSICAL {
            return Ok(Some(point));
        }
        if base.surface.kind == SurfaceKind::CliffLedge
            && let Some(piece) = memo.cliff(position)?
            && piece.anchor
        {
            point.decoration = Some(LandscapeDecoration {
                tile: position,
                family: DecorationFamily::Cliff,
                variant: piece.variant,
                orientation: piece.facing,
            });
        }
        if point.resource.is_none()
            && (rock || terrain.passable)
            && base.passable
            && base.water == crate::WaterKind::None
            && dressing::uncultivated(sample.historical_land_use)
            && dressing::allows_dressing(reserved)
        {
            let roll = memo.dressing_roll(position);
            let mut variant = (roll >> 8) as u8;
            let family = if rock {
                let (family, piece) = composition.pile(position, terrain, roll)?;
                variant = piece.unwrap_or(variant);
                family
            } else {
                dressing::family(self, position, terrain, appearance, roll)
            };
            if let Some(family) = family {
                point.decoration = Some(LandscapeDecoration {
                    tile: position,
                    family,
                    variant,
                    orientation: ((roll >> 16) & 7) as u8,
                });
            }
        }
        Ok(Some(point))
    }

    fn landscape_base_at(
        &self,
        position: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<Tile>, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        if !self.landscape_in_bounds(position) {
            return Ok(None);
        }
        if self.provider.is_some() {
            provider::sample_base_tile(self, position, cancelled).map(Some)
        } else {
            Ok(Some(self.sample_base_tile(position)))
        }
    }

    #[cfg(test)]
    fn landscape_resource_reserved(
        &self,
        position: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let Some(x) = position.x.checked_add(dx) else {
                    continue;
                };
                let Some(y) = position.y.checked_add(dy) else {
                    continue;
                };
                let candidate = TileCoord::new(x, y);
                if let Some(base) = self.landscape_base_at(candidate, cancelled)?
                    && resources::candidate_unreserved(self, candidate, base).is_some()
                {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    #[cfg(test)]
    fn landscape_resource_at(
        &self,
        position: TileCoord,
        base: Tile,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<ResourceNode>, EnvironmentPageError> {
        let Some(node) = resources::candidate_unreserved(self, position, base) else {
            return Ok(None);
        };
        for dy in -1..=1 {
            for dx in -1..=1 {
                if (dx == 0) == (dy == 0) {
                    continue;
                }
                let Some(x) = position.x.checked_add(dx) else {
                    continue;
                };
                let Some(y) = position.y.checked_add(dy) else {
                    continue;
                };
                let neighbor = TileCoord::new(x, y);
                if let Some(sample) = self.landscape_base_at(neighbor, cancelled)?
                    && sample.passable
                    && sample.surface.walkable()
                    && (i32::from(base.game_height_level) - i32::from(sample.game_height_level))
                        .abs()
                        <= 1
                    && resources::candidate_unreserved(self, neighbor, sample).is_none()
                {
                    return Ok(Some(node));
                }
            }
        }
        Ok(None)
    }
}

#[path = "chunks/tests.rs"]
#[cfg(test)]
mod tests;

#[path = "chunks/families.rs"]
mod families;
#[path = "chunks/variety.rs"]
mod variety;
