//! Terrain queries shared by the incremental planner's map and uniform worlds.
use crate::{EdgePassability, EnvironmentPageError, MapChunkGenerator, ResourceOverlay};
use aoe_core::TileCoord;

/// Ground a route search reads. Answers must not change during one poll (a
/// poll memoizes them), and a step's cost may depend only on its target tile
/// and on whether the step is diagonal.
pub trait RouteTerrain {
    /// Live land movement can share a component corridor on its exact ground.
    /// The second value is the game tick. Unfinished proofs advance once
    /// per tick, independent of how many marchers ask. A synchronous
    /// query with no game clock uses zero to settle the proof in one call.
    fn march_graph(&self) -> Option<(&crate::PortalAnswers, u64, &MapChunkGenerator)> {
        None
    }

    /// Short blocked approaches can finish on a local patch of land.
    fn bend_radius(&self) -> u32 {
        24
    }

    fn march_mask(&self, _overlay: &ResourceOverlay, _at: TileCoord) -> Option<u8> {
        None
    }

    /// Adapters with cheap shared ground/edge answers can omit the temporary
    /// per-poll maps. This changes neither search work charges nor outcomes.
    fn memoize_route_queries(&self) -> bool {
        true
    }

    /// Static map guidance is optional for other movement domains.
    fn route_generator(&self) -> Option<&MapChunkGenerator> {
        None
    }

    /// Portal routes of earlier ticks this search may reuse, and the tick it
    /// runs in (`hierarchy/answers.rs`); `None` searches alone.
    fn shared_portal_answers(&self) -> Option<(&crate::PortalAnswers, u64)> {
        None
    }

    /// Tile legs of earlier ticks this search may reuse, the tick it runs
    /// in and the view of the ground it reads (a player's gate admission,
    /// `hierarchy/answers/legs.rs`); `None` searches alone.
    fn shared_legs(&self) -> Option<(&crate::PortalAnswers, u64, u32)> {
        None
    }

    fn route_walkable(
        &self,
        overlay: &ResourceOverlay,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError>;

    fn route_edge_clear(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError>;

    /// Whether a finished road lies near enough to the way between two tiles
    /// to be worth asking `road_way`.
    fn roads_near(&self, _from: TileCoord, _to: TileCoord) -> bool {
        false
    }

    /// Whether `tile` carries a finished road.
    fn road_tile(&self, _tile: TileCoord) -> bool {
        false
    }

    /// The stretch of road that brings a walker from `from` to `to` for the
    /// least cost, with straight lines to it and from it, when the whole
    /// costs less than `walk`; and the work of looking for it, which rests
    /// on the roads alone and not on what was asked before.
    fn road_way(
        &self,
        _overlay: &ResourceOverlay,
        _from: TileCoord,
        _to: TileCoord,
        _walk: u64,
        _cancelled: &dyn Fn() -> bool,
    ) -> (Option<super::RoadWay>, u32) {
        (None, 0)
    }

    /// A kept answer for the step a search takes from `from` by `offset`
    /// on `overlay`, exactly as `route_neighbor_clear` would read it; `None`
    /// reads the ground.
    fn route_neighbor_known(
        &self,
        _overlay: &ResourceOverlay,
        _from: TileCoord,
        _offset: (i32, i32),
    ) -> Option<bool> {
        None
    }

    /// A kept answer whether `tile` is walkable on `overlay`, exactly as
    /// `route_walkable` would read it; `None` reads the ground.
    fn route_tile_known(&self, _overlay: &ResourceOverlay, _tile: TileCoord) -> Option<bool> {
        None
    }

    fn route_overlay_edge_clear(
        &self,
        overlay: &ResourceOverlay,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        match overlay.bridge_edge(from, to) {
            Some(clear) => Ok(clear),
            None => self.route_edge_clear(from, to, cancelled),
        }
    }

    fn route_step_cost(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<u32, EnvironmentPageError>;
}

impl RouteTerrain for MapChunkGenerator {
    fn route_generator(&self) -> Option<&MapChunkGenerator> {
        Some(self)
    }

    fn route_walkable(
        &self,
        overlay: &ResourceOverlay,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        let Some(cell) = self.walk_at_with_cancel(tile, cancelled)? else {
            return Ok(false);
        };
        Ok(!overlay.blocks_tile(tile)
            && (cell.passable || overlay.bridge_connections(tile).is_some())
            && cell.node.is_none_or(|node| !overlay.blocks_node(node)))
    }

    fn route_edge_clear(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        Ok(matches!(
            self.edge_between_with_cancel(from, to, cancelled)?,
            EdgePassability::Passable
        ))
    }

    fn route_step_cost(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<u32, EnvironmentPageError> {
        let base = if from.x == to.x || from.y == to.y {
            super::super::ORTHOGONAL_COST
        } else {
            super::super::DIAGONAL_COST
        };
        let multiplier = if self
            .walk_at_with_cancel(to, cancelled)?
            .is_some_and(|cell| cell.mud)
        {
            3
        } else {
            2
        };
        Ok(base * multiplier / 2)
    }
}
