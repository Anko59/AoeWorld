use super::*;
use std::cell::Cell;

struct Observed<'a> {
    grid: &'a Grid,
    chunks: Cell<u32>,
    tiles: Cell<u32>,
}
impl RegionGround for Observed<'_> {
    fn tile(&self, tile: TileCoord) -> RegionTile {
        self.tiles.set(self.tiles.get() + 1);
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
        tiles: Cell::new(0),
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
fn a_region_refusal_skips_the_ray_for_other_tiles_until_ground_changes() {
    let mut grid = Grid::new(96, 64);
    for y in 0..64 {
        grid.set(TileCoord::new(48, y), RegionTile::Blocked);
    }
    let mut regions = Regions::new(96, 64, LandBucket::Small);
    let ground = Observed {
        grid: &grid,
        chunks: Cell::new(0),
        tiles: Cell::new(0),
    };
    assert_eq!(
        regions.reachable_bounded(
            &ground,
            1,
            TileCoord::new(10, 10),
            TileCoord::new(80, 10),
            32
        ),
        RegionReachability::Unreachable
    );
    let searched = regions.stats().searched;
    assert!(searched > 0);
    ground.tiles.set(0);
    for y in 11..15 {
        assert_eq!(
            regions.reachable_bounded(&ground, 1, TileCoord::new(12, y), TileCoord::new(82, y), 32),
            RegionReachability::Unreachable
        );
    }
    assert_eq!(regions.stats().searched, searched);
    assert_eq!(
        ground.tiles.get(),
        0,
        "a known refusal must not trace a ray"
    );

    grid.set(TileCoord::new(48, 12), RegionTile::Open);
    regions.invalidate(TileCoord::new(48, 12), TileCoord::new(49, 13));
    assert!(
        regions
            .reachable_bounded(&grid, 1, TileCoord::new(12, 12), TileCoord::new(82, 12), 32)
            .is_reachable()
    );
}

#[test]
fn a_route_refusal_keeps_adjacent_frontiers_available_in_the_same_goal_region() {
    let mut grid = Grid::new(96, 64);
    for y in 0..64 {
        for dy in -1..=1 {
            let (left, right) = (TileCoord::new(47, y), TileCoord::new(48, y + dy));
            grid.walls.insert((left, right));
            grid.walls.insert((right, left));
        }
    }
    let mut regions = Regions::new(96, 64, LandBucket::Small);
    let from = TileCoord::new(10, 10);
    let deep = TileCoord::new(50, 10);
    let beside = TileCoord::new(48, 10);
    regions.remember_failed_route(&grid, 1, from, deep, 32);
    assert_eq!(
        regions.current_query(1, from, deep),
        regions.current_query(1, from, beside)
    );
    assert!(regions.cached_route_refusal(&grid, 1, from, deep, 32));
    assert!(!regions.cached_route_refusal(&grid, 1, from, beside, 32));
}

#[test]
fn a_route_failure_can_remember_a_disconnection_beyond_the_issue_bound() {
    let mut grid = Grid::new(384, 384);
    for y in 0..384 {
        grid.set(TileCoord::new(192, y), RegionTile::Blocked);
    }
    let (from, to) = (TileCoord::new(25, 16), TileCoord::new(360, 16));
    let mut regions = Regions::new(384, 384, LandBucket::Small);
    assert_eq!(
        regions.reachable_bounded(&grid, 1, from, to, 64),
        RegionReachability::Unknown
    );
    assert!(!regions.cached_route_refusal(&grid, 1, from, to, 64));
    regions.remember_failed_route(&grid, 1, from, to, 256);
    let searched = regions.stats().searched;
    assert!(regions.cached_route_refusal(&grid, 1, from, to, 64));
    assert!(regions.cached_route_refusal(
        &grid,
        1,
        TileCoord::new(26, 17),
        TileCoord::new(361, 17),
        64
    ));
    assert_eq!(regions.stats().searched, searched);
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

#[test]
fn resumed_walk_respects_budget_and_restarts_after_a_wall_edit() {
    let mut grid = Grid::new(1024, 1024);
    let mut regions = Regions::new(1024, 1024, LandBucket::Small);
    let from = TileCoord::new(416, 512);
    let to = TileCoord::new(608, 512);
    for y in 256..768 {
        grid.set(TileCoord::new(512, y), RegionTile::Blocked);
    }
    let ask = |grid: &Grid, regions: &mut Regions, tick| {
        let before = regions.stats().searched;
        let result = regions.resume_walk(grid, 1, from, to, 64, tick);
        assert!(regions.stats().searched - before <= 64);
        assert_eq!(regions.stats().global_rebuilds, 0);
        result
    };
    assert_eq!(ask(&grid, &mut regions, 0), RegionReachability::Unknown);
    let before = regions.stats().searched;
    assert_eq!(ask(&grid, &mut regions, 0), RegionReachability::Unknown);
    assert_eq!(regions.stats().searched, before);
    assert!((1..16).any(|tick| ask(&grid, &mut regions, tick).is_reachable()));
    for y in 0..1024 {
        grid.set(TileCoord::new(512, y), RegionTile::Blocked);
    }
    regions.invalidate(TileCoord::new(512, 0), TileCoord::new(513, 1024));
    let mut result = RegionReachability::Unknown;
    for tick in 16..36 {
        result = ask(&grid, &mut regions, tick);
        assert!(!result.is_reachable());
    }
    assert_eq!(result, RegionReachability::Unreachable);
}

#[test]
fn a_short_flood_is_shared_only_until_a_larger_request_or_a_local_edit() {
    let mut grid = Grid::new(640, 64);
    let (from, to) = (TileCoord::new(10, 10), TileCoord::new(630, 10));
    let mut regions = Regions::new(640, 64, LandBucket::Small);
    for limit in [4, 4, 1, 3] {
        assert_eq!(
            regions.reachable_bounded(&grid, 1, from, to, limit),
            RegionReachability::Unknown
        );
        assert_eq!(regions.stats().searched, 4);
    }
    assert_eq!(
        regions.reachable_bounded(&grid, 1, from, to, 5),
        RegionReachability::Unknown
    );
    assert_eq!(regions.stats().searched, 9);
    grid.set(TileCoord::new(20, 20), RegionTile::Blocked);
    regions.invalidate(TileCoord::new(20, 20), TileCoord::new(21, 21));
    assert_eq!(
        regions.reachable_bounded(&grid, 1, from, to, 4),
        RegionReachability::Unknown
    );
    assert_eq!(regions.stats().searched, 13);
    assert_eq!(
        regions.reachable_bounded(&grid, 1, from, to, 128),
        RegionReachability::Straight
    );
}

#[test]
fn a_refused_walk_is_known_until_ground_beside_it_changes() {
    let mut grid = Grid::new(256, 256);
    let mut regions = Regions::new(256, 256, LandBucket::Small);
    let (from, to) = (TileCoord::new(10, 10), TileCoord::new(200, 200));
    for y in 0..256 {
        grid.set(TileCoord::new(50, y), RegionTile::Blocked);
    }
    assert!(
        !regions.walk_refused(1, from, to, 0),
        "nobody has looked yet"
    );
    let found = (0..16)
        .map(|tick| regions.resume_walk(&grid, 1, from, to, 64, tick))
        .find(|&found| found != RegionReachability::Unknown);
    assert_eq!(found, Some(RegionReachability::Unreachable));
    // Everybody on the same two grounds shares the answer; nobody searches.
    let searched = regions.stats().searched;
    let (beside, near) = (TileCoord::new(12, 14), TileCoord::new(203, 198));
    assert!(regions.walk_refused(1, from, to, 20));
    assert!(regions.walk_refused(1, beside, near, 20));
    assert!(!regions.walk_refused(1, to, from, 20), "the other way");
    assert!(!regions.walk_refused(2, from, to, 20), "another player");
    assert_eq!(regions.stats().searched, searched);
    // A tree falls far from the closed side: the answer stands.
    regions.invalidate(TileCoord::new(230, 20), TileCoord::new(231, 21));
    assert!(regions.walk_refused(1, from, to, 21));
    // The wall opens: it is asked anew.
    grid.set(TileCoord::new(50, 128), RegionTile::Open);
    regions.invalidate(TileCoord::new(50, 128), TileCoord::new(51, 129));
    assert!(!regions.walk_refused(1, from, to, 22));
    assert!((22..40).any(|tick| {
        regions
            .resume_walk(&grid, 1, from, to, 64, tick)
            .is_reachable()
    }));
    assert!(!regions.walk_refused(1, from, to, 40));
}
