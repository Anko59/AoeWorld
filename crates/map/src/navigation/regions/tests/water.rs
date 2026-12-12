use super::*;

#[test]
fn water_halos_match_the_edge_classifier_at_coasts_corners_and_map_limits() {
    let mut grid = Grid::new(73, 65);
    let mut random = Lcg(19);
    for pass in 0..5 {
        for y in 0..grid.size.1 {
            for x in 0..grid.size.0 {
                let kind = if random.next() % 4 < pass {
                    RegionTile::Blocked
                } else {
                    RegionTile::Open
                };
                grid.set(TileCoord::new(x, y), kind);
            }
        }
        for y in 0..3 {
            for x in 0..3 {
                let key = (x, y);
                let read = std::cell::Cell::new(0);
                let actual = RegionChunk::from_water(key, grid.size, |tile| {
                    read.set(read.get() + 1);
                    grid.tile(tile) == RegionTile::Open
                });
                let want = label::classified(&grid, key, grid.size);
                assert_eq!(
                    actual.signature, want.signature,
                    "chunk {key:?}, trial {pass}"
                );
                assert!(read.get() <= 34 * 34);
            }
        }
    }
}
