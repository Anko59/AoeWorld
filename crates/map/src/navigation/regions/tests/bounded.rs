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

#[test]
fn shared_border_rechecks_gates_and_previously_closed_doors() {
    use RegionReachability::{Connected, Unreachable};
    let mut grid = walled_base();
    let mut regions = Regions::new(120, 110, LandBucket::Small);
    let from = TileCoord::new(50, 80);
    let ring = aoe_core::TileRect::from_xywh(47, 45, 6, 6);
    let ask = |regions: &mut Regions, grid: &Grid, player| {
        regions.reachable_border_bounded(grid, player, from, ring, 64)
    };
    assert_eq!(ask(&mut regions, &grid, 1), Connected);
    assert_eq!(ask(&mut regions, &grid, 2), Unreachable);
    grid.open_gates.insert(7);
    regions.gate_changed(7, &grid);
    assert_eq!(ask(&mut regions, &grid, 2), Connected);
    grid.locked_gates.insert(7);
    regions.gate_changed(7, &grid);
    assert_eq!(ask(&mut regions, &grid, 1), Unreachable);
    grid.locked_gates.remove(&7);
    regions.gate_changed(7, &grid);
    for tile in ring.border_tiles() {
        grid.set(tile, RegionTile::Blocked);
    }
    regions.invalidate(ring.min, ring.max);
    assert_eq!(ask(&mut regions, &grid, 1), Unreachable);
    grid.set(ring.min, RegionTile::Open);
    regions.invalidate(ring.min, TileCoord::new(48, 46));
    assert_eq!(ask(&mut regions, &grid, 1), Connected);
}

#[test]
fn border_and_contact_queries_match_individual_walks_at_each_budget() {
    use RegionReachability::{Connected, Unknown, Unreachable};
    let mut grid = random_grid(91, 128, 96, 17);
    let mut regions = Regions::new(128, 96, LandBucket::Small);
    let mut rng = Lcg(91);
    for step in 0..40 {
        let from = TileCoord::new((rng.next() % 128) as i32, (rng.next() % 96) as i32);
        let ring = aoe_core::TileRect::from_xywh(30, 29, 6, 5);
        let mut tiles: Vec<_> = ring.border_tiles().collect();
        tiles.sort_unstable_by_key(|t| {
            let (dx, dy) = (t.x.abs_diff(from.x), t.y.abs_diff(from.y));
            (dx.max(dy), dx.min(dy), t.y, t.x)
        });
        for limit in [64, 0, 1, 4] {
            let mut reference = Regions::new(128, 96, LandBucket::Small);
            let mut seen = BTreeSet::new();
            let mut expected = Unreachable;
            for &tile in &tiles {
                if let Some(node) = reference.local_ground(&grid, tile)
                    && seen.insert(node)
                {
                    match reference.reachable_bounded(&grid, 1, from, tile, limit) {
                        Unreachable => {}
                        Unknown => expected = Unknown,
                        _ => {
                            expected = Connected;
                            break;
                        }
                    }
                }
            }
            assert_eq!(
                regions.reachable_border_bounded(&grid, 1, from, ring, limit),
                expected
            );
            assert_eq!(
                regions.reachable_contacts_bounded(&grid, 1, from, tiles.iter().copied(), limit),
                expected
            );
        }
        let tile = tiles[step % tiles.len()];
        grid.set(tile, RegionTile::Blocked);
        regions.invalidate(tile, TileCoord::new(tile.x + 1, tile.y + 1));
        if step % 5 == 0 {
            regions.flush(&grid);
        }
    }
}
