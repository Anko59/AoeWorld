use super::{MAX_ROUTE_PLANNER_NODES, MAX_ROUTE_PLANNER_WORK, RouteTerrain, Terminal};
use super::{frontier::Frontier, records::Records};
use crate::{EnvironmentPageError, ResourceOverlay};
use aoe_core::TileCoord;
use std::cmp::Ordering;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct SearchState {
    pub(super) open: Frontier,
    pub(super) records: Records,
    pub(super) active: Option<ActiveExpansion>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct SearchRecord(u64);

impl SearchRecord {
    const COST_BITS: u32 = 60;
    const COST_MASK: u64 = (1 << Self::COST_BITS) - 1;
    const COMPACT_COST_BITS: u32 = 28;
    const COMPACT_COST_MASK: u32 = (1 << Self::COMPACT_COST_BITS) - 1;

    /// The edge from the parent occupies the high four bits. Its ordinal in
    /// the 3×3 neighbourhood is 4 for the centre, used by the root.
    fn new(cost: u64, (dx, dy): (i32, i32)) -> Self {
        // Each edge costs at most u32::MAX and spends one unit of leg work.
        const _: () =
            assert!(MAX_ROUTE_PLANNER_WORK as u64 * u32::MAX as u64 <= SearchRecord::COST_MASK);
        debug_assert!(cost <= Self::COST_MASK);
        debug_assert!((-1..=1).contains(&dx) && (-1..=1).contains(&dy));
        let edge = ((dy + 1) * 3 + dx + 1) as u64;
        Self((edge << Self::COST_BITS) | cost)
    }

    /// The cost and the edge from the parent, the same for a compact and a
    /// wide record. With the tile it is all a record says.
    pub(super) fn bits(self) -> u64 {
        self.0
    }

    pub(super) fn cost(self) -> u64 {
        self.0 & Self::COST_MASK
    }

    pub(super) fn compact(self) -> Option<u32> {
        let cost = self.cost();
        if cost > u64::from(Self::COMPACT_COST_MASK) {
            return None;
        }
        let edge = (self.0 >> Self::COST_BITS) as u32;
        Some((edge << Self::COMPACT_COST_BITS) | cost as u32)
    }

    pub(super) fn from_compact(value: u32) -> Self {
        let edge = u64::from(value >> Self::COMPACT_COST_BITS);
        let cost = u64::from(value & Self::COMPACT_COST_MASK);
        Self((edge << Self::COST_BITS) | cost)
    }

    pub(super) fn parent(self, tile: TileCoord) -> Option<TileCoord> {
        let edge = (self.0 >> Self::COST_BITS) as i32;
        (edge != 4).then(|| TileCoord::new(tile.x - (edge % 3 - 1), tile.y - (edge / 3 - 1)))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct ActiveExpansion {
    pub(super) tile: TileCoord,
    pub(super) cost: u64,
    pub(super) next_neighbor: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct OpenNode {
    pub(super) total: u64,
    pub(super) cost: u64,
    pub(super) tile: TileCoord,
}

impl OpenNode {
    fn new(total: u64, cost: u64, tile: TileCoord) -> Self {
        Self { total, cost, tile }
    }
}

impl Ord for OpenNode {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.total, self.cost, self.tile.y, self.tile.x).cmp(&(
            other.total,
            other.cost,
            other.tile.y,
            other.tile.x,
        ))
    }
}

impl PartialOrd for OpenNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl SearchState {
    pub(super) fn retained_entries(&self) -> usize {
        self.open
            .len()
            .saturating_add(self.records.len())
            .saturating_add(usize::from(self.active.is_some()))
    }

    pub(super) fn new(origin: TileCoord, destination: TileCoord) -> Self {
        let mut open = Frontier::default();
        open.insert(OpenNode::new(
            super::heuristic(origin, destination),
            super::super::priority_cost(0),
            origin,
        ));
        let mut records = Records::new(origin);
        records.insert(origin, SearchRecord::new(0, (0, 0)));
        Self {
            open,
            records,
            active: None,
        }
    }
}

pub(super) struct ExpansionContext<'a> {
    destination: TileCoord,
    terrain: &'a dyn RouteTerrain,
    overlay: &'a ResourceOverlay,
    cancelled: &'a dyn Fn() -> bool,
    proof_overlay: Option<&'a ResourceOverlay>,
}

impl<'a> ExpansionContext<'a> {
    pub(super) fn new(
        destination: TileCoord,
        terrain: &'a dyn RouteTerrain,
        overlay: &'a ResourceOverlay,
        cancelled: &'a dyn Fn() -> bool,
    ) -> Self {
        Self {
            destination,
            terrain,
            overlay,
            cancelled,
            proof_overlay: None,
        }
    }

    pub(super) fn with_proof_overlay(mut self, overlay: Option<&'a ResourceOverlay>) -> Self {
        self.proof_overlay = overlay;
        self
    }

    pub(super) fn expand_neighbor(
        &self,
        search: &mut SearchState,
        active: ActiveExpansion,
        offset: (i32, i32),
    ) -> Result<(), Terminal> {
        let (delta_x, delta_y) = offset;
        let next = TileCoord::new(active.tile.x + delta_x, active.tile.y + delta_y);
        // Step costs are unsigned, so a record no costlier than this tile
        // already dominates every edge into `next`: skip its terrain reads.
        // Cancellation is still observed exactly where a read would check it.
        let known = search.records.get(&next).map(SearchRecord::cost);
        if known.is_some_and(|known| known <= active.cost) {
            if (self.cancelled)() {
                return Err(Terminal::Environment(EnvironmentPageError::Cancelled));
            }
            return Ok(());
        }
        if !neighbor_clear(
            self.terrain,
            self.overlay,
            active.tile,
            offset,
            self.cancelled,
        )? {
            return Ok(());
        }
        if let Some(snapshot) = self.proof_overlay
            && !self.proof_clear(snapshot, active.tile, next, offset)?
        {
            return Ok(());
        }
        let next_cost = active
            .cost
            .saturating_add(u64::from(self.terrain.route_step_cost(
                active.tile,
                next,
                self.cancelled,
            )?));
        // Terrain reads do not touch the search, so `known` is still current.
        if known.is_some_and(|known| known <= next_cost) {
            return Ok(());
        }
        let new_record = known.is_none();
        let retained_after_insert = search
            .retained_entries()
            .saturating_add(1)
            .saturating_add(usize::from(new_record));
        if retained_after_insert > MAX_ROUTE_PLANNER_NODES {
            return Err(Terminal::SearchLimit);
        }
        search
            .records
            .insert(next, SearchRecord::new(next_cost, offset));
        search.open.insert(OpenNode::new(
            next_cost.saturating_add(super::heuristic(next, self.destination)),
            super::super::priority_cost(next_cost),
            next,
        ));
        Ok(())
    }
}

impl ExpansionContext<'_> {
    /// The reverse edge and corners must also be clear in the proof snapshot.
    /// When the snapshot is the current overlay itself, its forward reads were
    /// already proved by `neighbor_clear`; only the reverse reads remain.
    fn proof_clear(
        &self,
        snapshot: &ResourceOverlay,
        tile: TileCoord,
        next: TileCoord,
        (delta_x, delta_y): (i32, i32),
    ) -> Result<bool, Terminal> {
        let same = std::ptr::eq(snapshot, self.overlay);
        // A clear kept step back from `next` holds both reverse reads (and
        // `tile`'s own ground besides): one mask read instead of the ground
        // (#978: 4M slow diagonal reads on Eurasia 11-30). Blocked or not
        // kept still reads the ground, as `tile` itself may be unwalkable.
        if same
            && self
                .terrain
                .route_neighbor_known(self.overlay, next, (-delta_x, -delta_y))
                == Some(true)
        {
            if (self.cancelled)() {
                return Err(Terminal::Environment(EnvironmentPageError::Cancelled));
            }
            return Ok(true);
        }
        if !same && !checked_walkable(self.terrain, snapshot, next, self.cancelled)? {
            return Ok(false);
        }
        if !self
            .terrain
            .route_overlay_edge_clear(snapshot, next, tile, self.cancelled)?
        {
            return Ok(false);
        }
        if delta_x == 0 || delta_y == 0 {
            return Ok(true);
        }
        let reverse = |overlay| {
            diagonal_clear_checked(
                self.terrain,
                overlay,
                next,
                -delta_x,
                -delta_y,
                self.cancelled,
            )
        };
        Ok(reverse(self.overlay)?
            && (same
                || (diagonal_clear_checked(
                    self.terrain,
                    snapshot,
                    tile,
                    delta_x,
                    delta_y,
                    self.cancelled,
                )? && reverse(snapshot)?)))
    }
}

pub(super) fn neighbor_offset(index: u8) -> (i32, i32) {
    match index {
        0 => (-1, -1),
        1 => (0, -1),
        2 => (1, -1),
        3 => (-1, 0),
        4 => (1, 0),
        5 => (-1, 1),
        6 => (0, 1),
        _ => (1, 1),
    }
}

pub(super) fn direction_index(delta_x: i32, delta_y: i32) -> Option<u8> {
    match (delta_x, delta_y) {
        (-1, -1) => Some(0),
        (0, -1) => Some(1),
        (1, -1) => Some(2),
        (-1, 0) => Some(3),
        (1, 0) => Some(4),
        (-1, 1) => Some(5),
        (0, 1) => Some(6),
        (1, 1) => Some(7),
        _ => None,
    }
}

pub(super) fn checked_walkable(
    terrain: &dyn RouteTerrain,
    overlay: &ResourceOverlay,
    tile: TileCoord,
    cancelled: &dyn Fn() -> bool,
) -> Result<bool, Terminal> {
    if cancelled() {
        return Err(Terminal::Environment(EnvironmentPageError::Cancelled));
    }
    if let Some(walkable) = terrain.route_tile_known(overlay, tile) {
        return Ok(walkable);
    }
    Ok(terrain.route_walkable(overlay, tile, cancelled)?)
}

/// The exact directed local edge read by an ordinary A* expansion.
pub(super) fn neighbor_clear(
    terrain: &dyn RouteTerrain,
    overlay: &ResourceOverlay,
    tile: TileCoord,
    offset: (i32, i32),
    cancelled: &dyn Fn() -> bool,
) -> Result<bool, Terminal> {
    if let Some(clear) = terrain.route_neighbor_known(overlay, tile, offset) {
        if cancelled() {
            return Err(Terminal::Environment(EnvironmentPageError::Cancelled));
        }
        return Ok(clear);
    }
    let (dx, dy) = offset;
    let next = TileCoord::new(tile.x + dx, tile.y + dy);
    // Pure predicates: evaluate the cheap destination test first and stop at
    // the first failure. The conjunction itself is unchanged.
    Ok(checked_walkable(terrain, overlay, next, cancelled)?
        && terrain.route_overlay_edge_clear(overlay, tile, next, cancelled)?
        && (dx == 0
            || dy == 0
            || diagonal_clear_checked(terrain, overlay, tile, dx, dy, cancelled)?))
}

fn diagonal_clear_checked(
    terrain: &dyn RouteTerrain,
    overlay: &ResourceOverlay,
    tile: TileCoord,
    delta_x: i32,
    delta_y: i32,
    cancelled: &dyn Fn() -> bool,
) -> Result<bool, Terminal> {
    if let Some(clear) =
        overlay.bridge_edge(tile, TileCoord::new(tile.x + delta_x, tile.y + delta_y))
    {
        return Ok(clear);
    }
    let horizontal = TileCoord::new(tile.x + delta_x, tile.y);
    let vertical = TileCoord::new(tile.x, tile.y + delta_y);
    Ok(checked_walkable(terrain, overlay, horizontal, cancelled)?
        && checked_walkable(terrain, overlay, vertical, cancelled)?
        && terrain.route_overlay_edge_clear(overlay, tile, horizontal, cancelled)?
        && terrain.route_overlay_edge_clear(overlay, tile, vertical, cancelled)?)
}

#[path = "search/tests.rs"]
#[cfg(test)]
mod tests;
