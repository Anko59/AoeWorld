use crate::{GameWorld, UnitKind};
use aoe_core::TileCoord;
use aoe_map::{EnvironmentPageError, ResourceOverlay, RouteTerrain};

/// Ship searches use movement's retained physical ground. Planner reservations
/// remain separate; collision notifications invalidate ground and edge chunks.
pub(crate) struct NavalNavigation<'a> {
    world: &'a GameWorld,
}

impl<'a> NavalNavigation<'a> {
    pub(crate) fn new(world: &'a GameWorld) -> Self {
        Self { world }
    }

    fn wet(
        &self,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        if self.world.economy.blocked_tiles.contains(&tile) {
            return if cancelled() {
                Err(EnvironmentPageError::Cancelled)
            } else {
                Ok(false)
            };
        }
        self.world
            .unit_tile_passable(UnitKind::FishingShip, tile, cancelled)
    }
}

impl RouteTerrain for NavalNavigation<'_> {
    fn memoize_route_queries(&self) -> bool {
        false
    }
    fn route_neighbor_known(
        &self,
        overlay: &ResourceOverlay,
        from: TileCoord,
        offset: (i32, i32),
    ) -> Option<bool> {
        // Every naval poll reads the empty overlay; another has bridges.
        std::ptr::eq(overlay, ResourceOverlay::empty())
            .then(|| self.world.naval_step_known(from, offset))?
    }
    fn route_walkable(
        &self,
        _: &ResourceOverlay,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        self.wet(tile, cancelled)
    }
    fn route_edge_clear(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        // Reservations live in `blocked_tiles` and change without a collision
        // notification, so they are tested here and never stored in the shared
        // physical edge answer.
        let blocked = |tile| self.world.economy.blocked_tiles.contains(&tile);
        let diagonal = from.x != to.x && from.y != to.y;
        if blocked(from)
            || blocked(to)
            || (diagonal
                && (blocked(TileCoord::new(from.x, to.y)) || blocked(TileCoord::new(to.x, from.y))))
        {
            return Ok(false);
        }
        let clear = self
            .world
            .unit_tile_passable(UnitKind::FishingShip, from, cancelled)?
            && self
                .world
                .unit_step_clear(UnitKind::FishingShip, from, to)?;
        Ok(clear)
    }
    fn route_step_cost(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<u32, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        Ok(if from.x == to.x || from.y == to.y {
            1024
        } else {
            1448
        })
    }
}

impl GameWorld {
    /// A ship's step from `from` by `offset` from kept ground alone: its
    /// tiles (both corners on a diagonal) are wet and unreserved. This is
    /// the walk, edge and corner reads of a search folded into one lock
    /// (#978: 19G of 78G on Asia 12-02); `None` while a tile is unread.
    pub(crate) fn naval_step_known(&self, from: TileCoord, (dx, dy): (i32, i32)) -> Option<bool> {
        if matches!(self.terrain, crate::Terrain::Uniform(_)) {
            return None;
        }
        let to = TileCoord::new(from.x + dx, from.y + dy);
        let corners = [TileCoord::new(from.x, to.y), TileCoord::new(to.x, from.y)];
        let tiles = [to, from, corners[0], corners[1]];
        let tiles = if dx == 0 || dy == 0 {
            &tiles[..2]
        } else {
            &tiles[..]
        };
        let cache = self.economy.movement_ground[1]
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        // The search's own read order, so stopping at a closed tile never
        // skips a read that would have failed first.
        for tile in tiles {
            if self.economy.blocked_tiles.contains(tile) || !cache.peek(*tile)? {
                return Some(false);
            }
        }
        Some(true)
    }

    pub(crate) fn unit_step_clear(
        &self,
        kind: UnitKind,
        from: TileCoord,
        to: TileCoord,
    ) -> Result<bool, EnvironmentPageError> {
        if from == to {
            return self.unit_tile_passable(kind, to, &|| false);
        }
        if matches!(self.terrain, crate::Terrain::Uniform(_)) {
            return Ok(!kind.is_naval() && self.terrain.crossable(from, to, self.config));
        }
        let cache = &self.economy.movement_ground[usize::from(kind.is_naval())];
        if let Some(clear) = cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_edge(from, to)
        {
            return Ok(clear);
        }
        let clear = if !kind.is_naval() {
            self.unit_tile_passable(kind, to, &|| false)?
                && self
                    .terrain
                    .crossable_with_cancel(from, to, self.config, &|| false)?
        } else {
            let wet = |tile| self.unit_tile_passable(kind, tile, &|| false);
            wet(to)?
                && (from.x == to.x
                    || from.y == to.y
                    || (wet(TileCoord::new(from.x, to.y))? && wet(TileCoord::new(to.x, from.y))?))
        };
        cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert_edge(from, to, clear);
        Ok(clear)
    }
}
