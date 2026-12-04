use super::*;
use std::cell::Cell;

struct Observed<'a> {
    grid: &'a Grid,
    chunks: Cell<u32>,
}
impl RegionGround for Observed<'_> {
    fn tile(&self, tile: TileCoord) -> RegionTile {
        self.grid.tile(tile)
    }
    fn edge_clear(&self, from: TileCoord, to: TileCoord) -> bool {
        self.grid.edge_clear(from, to)
    }
    fn gate_owner(&self, gate: u32) -> u32 {
        self.grid.gate_owner(gate)
    }
    fn chunk(&self, _: (i32, i32), _: (i32, i32)) -> Option<RegionChunk> {
        self.chunks.set(self.chunks.get() + 1);
        None
    }
}

#[test]
fn exhausted_region_lookup_is_unknown_and_independent_of_cache_warming() {
    let mut grid = Grid::new(640, 64);
    for y in 0..64 {
        grid.set(TileCoord::new(320, y), RegionTile::Blocked);
    }
    let ground = Observed {
        grid: &grid,
        chunks: Cell::new(0),
    };
    let mut regions = Regions::new(640, 64, LandBucket::Small);
    let (from, to) = (TileCoord::new(10, 10), TileCoord::new(630, 10));
    assert_eq!(
        regions.reachable_bounded(&ground, 1, from, to, 0),
        RegionReachability::Unknown
    );
    assert_eq!(ground.chunks.get(), 0);
    assert_eq!(
        regions.reachable_bounded(&ground, 1, from, to, 4),
        RegionReachability::Unknown
    );
    assert!(
        ground.chunks.get() <= 2 + 8 * 4,
        "region lookup exceeded its node bound"
    );
    assert!(!regions.reachable(&ground, 1, from, to));
    assert_eq!(
        regions.reachable_bounded(&ground, 1, from, to, 4),
        RegionReachability::Unknown
    );
    assert!(regions.component(&ground, from).is_some());
    assert_eq!(
        regions.reachable_bounded(&ground, 1, from, to, 4),
        RegionReachability::Unknown
    );
}

#[test]
fn bounded_region_lookup_can_certify_a_detour_or_a_small_sealed_endpoint() {
    let mut grid = Grid::new(96, 64);
    for y in 0..56 {
        grid.set(TileCoord::new(48, y), RegionTile::Blocked);
    }
    let mut regions = Regions::new(96, 64, LandBucket::Small);
    let (from, to) = (TileCoord::new(10, 10), TileCoord::new(80, 10));
    assert_eq!(
        regions.reachable_bounded(&grid, 1, from, to, 32),
        RegionReachability::Connected
    );
    for tile in [
        TileCoord::new(79, 10),
        TileCoord::new(81, 10),
        TileCoord::new(80, 9),
        TileCoord::new(80, 11),
    ] {
        grid.set(tile, RegionTile::Blocked);
    }
    regions.invalidate(TileCoord::new(78, 8), TileCoord::new(83, 13));
    assert_eq!(
        regions.reachable_bounded(&grid, 1, from, to, 32),
        RegionReachability::Unreachable
    );
}

#[test]
fn clear_witnesses_are_distinct_from_graph_only_connectivity() {
    let grid = Grid::new(96, 64);
    let mut regions = Regions::new(96, 64, LandBucket::Small);
    assert_eq!(
        regions.reachable_bounded(&grid, 1, TileCoord::new(10, 10), TileCoord::new(80, 10), 32),
        RegionReachability::Straight
    );
}

#[test]
fn a_cached_ray_between_other_endpoints_does_not_spend_the_flood_allowance() {
    let mut grid = Grid::new(96, 64);
    grid.set(TileCoord::new(48, 10), RegionTile::Blocked);
    let (from, to) = (TileCoord::new(10, 10), TileCoord::new(80, 10));
    let mut cold = Regions::new(96, 64, LandBucket::Small);
    assert_eq!(
        cold.reachable_bounded(&grid, 1, from, to, 32),
        RegionReachability::Connected
    );

    let mut warm = Regions::new(96, 64, LandBucket::Small);
    let (ray_from, ray_to) = (TileCoord::new(10, 20), TileCoord::new(80, 20));
    assert_eq!(warm.lazy_node(&grid, from), warm.lazy_node(&grid, ray_from));
    assert_eq!(warm.lazy_node(&grid, to), warm.lazy_node(&grid, ray_to));
    assert!(warm.reachable(&grid, 1, ray_from, ray_to));
    assert_eq!(warm.stats().searched, 0, "the warm proof came from a ray");
    assert_eq!(
        warm.reachable_bounded(&grid, 1, from, to, 32),
        RegionReachability::Connected
    );
}

#[test]
fn bounded_queries_preserve_dirty_labels_of_a_materialized_region_graph() {
    let mut grid = Grid::new(96, 64);
    let mut regions = Regions::new(96, 64, LandBucket::Small);
    let (from, to) = (TileCoord::new(10, 10), TileCoord::new(80, 10));
    assert!(regions.component(&grid, from).is_some());
    for y in 0..64 {
        grid.set(TileCoord::new(48, y), RegionTile::Blocked);
    }
    regions.invalidate(TileCoord::new(48, 0), TileCoord::new(49, 64));
    let _ = regions.reachable_bounded(&grid, 1, from, to, 64);
    assert!(
        !regions.reachable(&grid, 1, from, to),
        "an optional lookup must not consume the full graph's dirty markers"
    );
}

#[test]
fn a_repeated_bounded_lookup_reuses_its_proof_only_within_its_own_allowance() {
    let mut grid = Grid::new(96, 64);
    for y in 0..56 {
        grid.set(TileCoord::new(48, y), RegionTile::Blocked);
    }
    let (from, to) = (TileCoord::new(10, 10), TileCoord::new(80, 10));
    let mut regions = Regions::new(96, 64, LandBucket::Small);
    let cold = |limit| {
        Regions::new(96, 64, LandBucket::Small).reachable_bounded(&grid, 1, from, to, limit)
    };
    assert_eq!(
        regions.reachable_bounded(&grid, 1, from, to, 32),
        RegionReachability::Connected
    );
    let flooded = regions.stats().searched;
    assert!(flooded > 1, "the detour must take a flood of several steps");
    // The same lookup on unchanged ground is the kept proof: no flood.
    assert_eq!(
        regions.reachable_bounded(&grid, 1, from, to, 32),
        RegionReachability::Connected
    );
    assert_eq!(regions.stats().searched, flooded);
    // A smaller allowance answers as a cold lookup does, warm or not.
    for limit in 1..=32 {
        assert_eq!(
            regions.reachable_bounded(&grid, 1, from, to, limit),
            cold(limit)
        );
    }
    assert_eq!(regions.stats().searched, flooded);
    // A ground edit retires the proof: the next lookup floods again.
    grid.set(TileCoord::new(20, 20), RegionTile::Blocked);
    regions.invalidate(TileCoord::new(20, 20), TileCoord::new(21, 21));
    assert_eq!(
        regions.reachable_bounded(&grid, 1, from, to, 32),
        RegionReachability::Connected
    );
    assert!(regions.stats().searched > flooded);
}
