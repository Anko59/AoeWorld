use super::Economy;
use aoe_core::TileCoord;
#[test]
fn blocked_membership_deduplicates_and_releases_empty_chunks() {
    let mut tiles = Economy::default().blocked_tiles;
    let points = [
        TileCoord::new(-1, -1),
        TileCoord::new(0, 0),
        TileCoord::new(31, 31),
        TileCoord::new(32, 32),
    ];
    tiles.extend(points);
    tiles.extend(points);
    assert_eq!(tiles.len(), 4);
    assert_eq!(tiles.resident_chunks(), 3);
    assert!(!tiles.insert(points[0]));
    assert!(tiles.remove(&points[1]));
    assert_eq!(tiles.resident_chunks(), 3);
    assert!(tiles.remove(&points[2]));
    assert_eq!(tiles.resident_chunks(), 2);
    assert!(!tiles.remove(&points[2]));
    for point in [points[0], points[3]] {
        assert!(tiles.remove(&point));
    }
    assert!(tiles.is_empty());
    assert_eq!(tiles.resident_chunks(), 0);
}

#[test]
fn blocked_membership_handles_full_chunks_and_integer_edges() {
    let mut tiles = Economy::default().blocked_tiles;
    for y in 0..32 {
        for x in 0..32 {
            assert!(tiles.insert(TileCoord::new(x, y)));
        }
    }
    assert_eq!(tiles.len(), 1024);
    assert_eq!(tiles.resident_chunks(), 1);
    for y in (0..32).rev() {
        for x in (0..32).rev() {
            assert!(tiles.contains(&TileCoord::new(x, y)));
            assert!(tiles.remove(&TileCoord::new(x, y)));
        }
    }
    for tile in [
        TileCoord::new(i32::MIN, i32::MIN),
        TileCoord::new(i32::MAX, i32::MAX),
        TileCoord::new(i32::MIN, i32::MAX),
        TileCoord::new(i32::MAX, i32::MIN),
    ] {
        assert!(tiles.insert(tile));
        assert!(tiles.contains(&tile));
        assert!(tiles.remove(&tile));
    }
    assert!(tiles.is_empty());
    assert_eq!(tiles.resident_chunks(), 0);
}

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
