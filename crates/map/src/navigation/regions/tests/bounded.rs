use super::*;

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
