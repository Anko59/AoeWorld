use super::*;

#[test]
fn the_ring_reads_each_tile_once_and_numbers_islands_by_first_tile() {
    // All four sides touch the edge. Diagonal corners do not connect.
    let rows = [b".#..#", b".##.#", b"#..#.", b"##.#."];
    let area = TileRect::from_xywh(27, 35, 5, 4);
    let mut seen = BTreeSet::new();
    let ground = Ground::flood(area, |t| {
        assert!(area.contains(t) && seen.insert(t));
        rows[(t.y - 35) as usize][(t.x - 27) as usize] == b'.'
    });
    assert_eq!(seen.len(), 20);
    assert_eq!(ground.size, [2, 3, 3, 2]);
    let at = |x, y| ground.at(TileCoord::new(27 + x, 35 + y));
    assert_eq!([at(0, 1), at(3, 1), at(2, 3), at(4, 3)], [0, 1, 2, 3]);
    assert_eq!(at(1, 0), NONE);
    assert_eq!(at(-1, 0), NONE);
    assert_eq!(at(5, 2), NONE);
    assert_eq!(at(2, 4), NONE);
}
