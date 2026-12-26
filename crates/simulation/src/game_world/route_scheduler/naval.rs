//! Water reachability for ships: lazy regions over navigable water. The ground
//! is a superset of the ship planner's (every wet tile is open, reservations
//! ignored), so a disconnection it proves holds for the planner too. A
//! diagonal needs both corners wet, as a ship's step does: joining two seas at
//! a single corner made every goal across it look reachable, and each search
//! then flooded its whole sea (#1378: about 4.75M tiles a time on Asia). Like the land layer it is a pure
//! cache and never hashed. Water barely changes (docks and blocked shore
//! tiles), so its reach sets are learned in full once and kept: two seas
//! too large for any bounded proof still cost one flood each, not a failed
//! search per order (Eurasia 11-30: a third of all route work). A prepared
//! package answers first: its water bodies (joined once at installation)
//! prove two seas apart without any flood; only tiles of one body, which
//! docks or bridges may still cut apart, reach the regions. The same regions
//! chart the turns of a course within one body (`chart_course`).
use crate::{GameWorld, Terrain, UnitKind};
use aoe_core::TileCoord;
use aoe_map::{LandBucket, RegionGround, RegionTile, Regions, RoutePlanner};
use std::cell::Cell;

/// The slot after the three land buckets in `GameWorld::regions`.
pub(crate) const NAVAL_REGIONS: usize = 3;

struct Water<'a> {
    world: &'a GameWorld,
    failed: Cell<bool>,
}

impl<'a> Water<'a> {
    fn of(world: &'a GameWorld) -> Self {
        Self {
            world,
            failed: Cell::new(false),
        }
    }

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
    fn chunk(&self, key: (i32, i32), size: (i32, i32)) -> Option<aoe_map::RegionChunk> {
        Some(aoe_map::RegionChunk::from_water(key, size, |tile| {
            self.wet(tile)
        }))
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
    fn gate_owner(&self, _: u32) -> u32 {
        aoe_map::ANY_PLAYER
    }
}

impl GameWorld {
    /// True only when a ship provably cannot sail from `from` to `to`: both
    /// are wet and the cached water regions do not join them. A failed
    /// terrain read is left to the route search.
    pub(crate) fn naval_route_disconnected(&self, from: TileCoord, to: TileCoord) -> bool {
        if !matches!(self.terrain, Terrain::Map { .. }) {
            return false;
        }
        let water = Water::of(self);
        if !water.wet(from) || !water.wet(to) {
            return false;
        }
        if self.separate_seas(from, to) {
            return true;
        }
        let any = aoe_map::ANY_PLAYER;
        let joined = self.with_water(|regions, water| regions.reachable(water, any, from, to));
        joined == Some(false)
    }

    /// Whether the prepared map holds the two tiles in different waters.
    fn separate_seas(&self, from: TileCoord, to: TileCoord) -> bool {
        let Terrain::Map { generator, .. } = &self.terrain else {
            return false;
        };
        let body = |tile| generator.static_water_body(tile).flatten();
        body(from)
            .zip(body(to))
            .is_some_and(|(start, goal)| start != goal)
    }

    /// Gives a ship's new route the points where its course turns round the
    /// land. Steering straight for the goal took it to the end of every bay
    /// on the way, and the search then flooded the bay to leave it (world12,
    /// 376k units: ships were 85% of all route search work).
    pub(crate) fn chart_course(&self, planner: &mut RoutePlanner) {
        if !planner.awaits_course() || !matches!(self.terrain, Terrain::Map { .. }) {
            return;
        }
        let (from, to) = (planner.origin(), planner.destination());
        if self.separate_seas(from, to) {
            return;
        }
        let course = self.with_water(|regions, water| regions.course(water, from, to));
        if let Some(Some(turns)) = course {
            planner.sail_by(turns);
        }
    }

    /// The regions a unit of `kind` moves over, with the ground they read; `None`
    /// after a failed terrain read.
    pub(crate) fn with_unit_regions<R>(
        &self,
        kind: UnitKind,
        read: impl FnOnce(&mut Regions, &dyn RegionGround) -> R,
    ) -> Option<R> {
        if kind.is_naval() {
            return self.with_water(|regions, water| read(regions, water));
        }
        let bucket = LandBucket::for_radius(kind.collision_radius()).unwrap_or(LandBucket::Large);
        self.with_regions(bucket, |regions, ground| read(regions, ground))
            .ok()
    }

    /// Reads the cached water regions; `None` after a failed terrain read,
    /// which drops them.
    fn with_water<R>(&self, read: impl FnOnce(&mut Regions, &Water<'_>) -> R) -> Option<R> {
        let water = Water::of(self);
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
        let answer = read(regions, &water);
        if !water.available() {
            *slot = None;
            return None;
        }
        Some(answer)
    }
}
