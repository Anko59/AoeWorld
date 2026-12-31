//! A scout's walk over the regions reads kept crossings: they must lapse with
//! the ground they were read from.
use super::*;
use crate::{RegionVisit, Rounds};

const SIDE: i32 = 224;

fn walk(regions: &mut Regions, grid: &Grid) -> Vec<RegionVisit> {
    let mut rounds = Rounds::new(1, TileCoord::new(5, 5));
    let known = |_| true;
    std::iter::from_fn(|| regions.next_round(grid, &mut rounds, &known)).collect()
}

fn fresh(grid: &Grid) -> Vec<RegionVisit> {
    walk(&mut Regions::new(SIDE, SIDE, LandBucket::Small), grid)
}

#[test]
fn a_walk_on_kept_crossings_follows_the_ground_as_it_changes() {
    for seed in [21, 22, 23] {
        let mut grid = random_grid(seed, SIDE, SIDE, 35);
        grid.set(TileCoord::new(5, 5), RegionTile::Open);
        let mut kept = Regions::new(SIDE, SIDE, LandBucket::Small);
        let first = walk(&mut kept, &grid);
        assert!(first.len() > 40, "{}", first.len());
        assert_eq!(first, fresh(&grid));
        assert_eq!(first, walk(&mut kept, &grid));
        // Close most of two chunk borders, one a row and one a column.
        for i in 8..150 {
            for tile in [TileCoord::new(i, 95), TileCoord::new(128, i)] {
                grid.set(tile, RegionTile::Blocked);
                kept.invalidate(tile, TileCoord::new(tile.x + 1, tile.y + 1));
            }
        }
        let after = walk(&mut kept, &grid);
        assert_ne!(first, after);
        assert_eq!(after, fresh(&grid));
    }
}

#[test]
fn labelling_an_area_labels_no_chunk_outside_it() {
    let grid = random_grid(24, SIDE, SIDE, 10);
    let mut regions = Regions::new(SIDE, SIDE, LandBucket::Small);
    let area = (TileCoord::new(-50, 40), TileCoord::new(70, 100));
    regions.load_area(&grid, area, &|| true);
    assert_eq!(regions.loaded_chunks(), 0);
    regions.load_area(&grid, area, &|| false);
    // Columns 0 to 2 and rows 1 to 3 of the seven by seven.
    assert_eq!(regions.loaded_chunks(), 9);
}
