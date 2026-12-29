use super::Economy;
use aoe_core::TileCoord;
#[test]
fn neighborhood_matches_point_queries_across_rows_and_chunk_seams() {
    let mut tiles = Economy::default().blocked_tiles;
    for x in -2..=65 {
        for y in -2..=65 {
            if (x + 3 * y) % 7 == 0 {
                tiles.insert(TileCoord::new(x, y));
            }
        }
    }
    for x in -1..=64 {
        for y in -1..=64 {
            let mask = tiles.neighborhood(TileCoord::new(x, y));
            for i in 0..9 {
                let at = TileCoord::new(x - 1 + i % 3, y - 1 + i / 3);
                assert_eq!(mask & (1 << i) != 0, tiles.contains(&at));
            }
        }
    }
}
