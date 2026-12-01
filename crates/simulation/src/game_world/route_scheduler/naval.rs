//! Water reachability for ships: lazy regions over navigable water. The ground
//! is a superset of the ship planner's (every wet tile is open, every step
//! between two wet tiles is allowed, diagonals included), so a disconnection
//! it proves holds for the planner too. Like the land layer it is a pure
//! cache and never hashed.
use crate::{GameWorld, Terrain, UnitKind};
use aoe_core::TileCoord;
use aoe_map::{LandBucket, RegionGround, RegionReachability, RegionTile, Regions};
use std::cell::Cell;

/// The slot after the three land buckets in `GameWorld::regions`.
pub(crate) const NAVAL_REGIONS: usize = 3;

/// Region nodes a ship's proof may expand. The search alternates sides, so a
/// lake or harbour of up to half this many regions is proven apart from a sea.
const NAVAL_PROOF_NODES: u32 = 64;

struct Water<'a> {
    world: &'a GameWorld,
    failed: Cell<bool>,
}

impl Water<'_> {
    fn wet(&self, tile: TileCoord) -> bool {
        match self
            .world
            .unit_tile_passable(UnitKind::FishingShip, tile, &|| false)
        {
            Ok(wet) => wet,
            Err(_) => {
                self.failed.set(true);
                false
            }
        }
    }
}

impl RegionGround for Water<'_> {
    fn available(&self) -> bool {
        !self.failed.get()
    }
    fn tile(&self, tile: TileCoord) -> RegionTile {
        if self.wet(tile) {
            RegionTile::Open
        } else {
            RegionTile::Blocked
        }
    }
    fn edge_clear(&self, from: TileCoord, to: TileCoord) -> bool {
        self.wet(from) && self.wet(to)
    }
    fn diagonal_override(&self, from: TileCoord, to: TileCoord) -> Option<bool> {
        Some(self.wet(from) && self.wet(to))
    }
    fn gate_owner(&self, _: u32) -> u32 {
        aoe_map::ANY_PLAYER
    }
}

impl GameWorld {
    /// True only when a ship provably cannot sail from `from` to `to`: both
    /// are wet and a bounded search over water ran one side dry. Anything
    /// else, including a failed terrain read, is left to the route search.
    pub(crate) fn naval_route_disconnected(&self, from: TileCoord, to: TileCoord) -> bool {
        if !matches!(self.terrain, Terrain::Map { .. }) {
            return false;
        }
        let water = Water {
            world: self,
            failed: Cell::new(false),
        };
        if !water.wet(from) || !water.wet(to) {
            return false;
        }
        let mut cache = self
            .regions
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let slot = &mut cache[NAVAL_REGIONS];
        let regions = slot.get_or_insert_with(|| {
            Regions::new(
                self.config.width_tiles,
                self.config.height_tiles,
                LandBucket::Small,
            )
        });
        let reach =
            regions.reachable_bounded(&water, aoe_map::ANY_PLAYER, from, to, NAVAL_PROOF_NODES);
        if !water.available() {
            *slot = None;
            return false;
        }
        reach == RegionReachability::Unreachable
    }
}
