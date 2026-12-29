use super::*;

#[test]
fn demand_labels_equal_the_complete_region_graph() {
    let grid = random_grid(14, 96, 80, 35);
    let mut lazy = Regions::new(96, 80, LandBucket::Small);
    let mut complete = Regions::new(96, 80, LandBucket::Small);
    complete.flush(&grid);
    let mut rng = Lcg(312);
    for _ in 0..30 {
        let from = TileCoord::new((rng.next() % 96) as i32, (rng.next() % 80) as i32);
        let to = TileCoord::new((rng.next() % 96) as i32, (rng.next() % 80) as i32);
        assert_eq!(
            lazy.reachable(&grid, 0, from, to),
            complete.reachable(&grid, 0, from, to)
        );
        assert_eq!(
            lazy.frontier(&grid, 0, from, to),
            complete.frontier(&grid, 0, from, to)
        );
    }
}

#[test]
fn a_foreign_gate_start_can_leave_across_a_chunk_boundary() {
    let mut grid = Grid::new(64, 64);
    grid.cells.fill(RegionTile::Blocked);
    grid.owners.insert(7, 1);
    for y in 30..34 {
        for x in 30..34 {
            grid.set(TileCoord::new(x, y), RegionTile::Gate(7));
        }
    }
    grid.set(TileCoord::new(32, 31), RegionTile::Blocked);
    for tile in [(34, 30), (35, 30), (35, 31)] {
        grid.set(TileCoord::new(tile.0, tile.1), RegionTile::Open);
    }
    let mut lazy = Regions::new(64, 64, LandBucket::Small);
    let mut complete = Regions::new(64, 64, LandBucket::Small);
    complete.flush(&grid);
    let (from, to) = (TileCoord::new(31, 31), TileCoord::new(35, 31));
    assert!(complete.reachable(&grid, 2, from, to));
    assert!(lazy.reachable(&grid, 2, from, to));
}
