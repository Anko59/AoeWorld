use super::*;

#[test]
fn packed_and_decoded_navigation_block_the_full_rock_footprint() {
    let generator = fixture(96, 20, 20_000);
    let piles = (0..3).flat_map(|y| (0..3).map(move |x| (x, y)));
    let center = piles
        .flat_map(|(x, y)| {
            generator
                .landscape_chunk_with_cancel(x, y, &|| false)
                .unwrap()
                .decorations
        })
        .find(|decoration| {
            let interior = 1..CHUNK_TILES - 1;
            decoration.family == DecorationFamily::Stone
                && interior.contains(&(decoration.tile.x % CHUNK_TILES))
                && interior.contains(&(decoration.tile.y % CHUNK_TILES))
        })
        .expect("steppe fixture grows a rock wholly inside a chunk")
        .tile;
    let mut bytes = Vec::new();
    let mut records = Vec::new();
    for y in 0..3 {
        for x in 0..3 {
            let start = bytes.len();
            bytes.extend(
                generator
                    .prepare_static_navigation_chunk(x, y, &|| false)
                    .unwrap()
                    .encode()
                    .unwrap(),
            );
            records.push(start..bytes.len());
        }
    }
    let snapshot = Arc::new(
        crate::NavigationSnapshot::from_storage(3, Arc::new(bytes), records, &|| false).unwrap(),
    );
    let loaded = fixture(96, 20, 20_000);
    loaded
        .install_navigation_snapshot(snapshot.clone())
        .unwrap();
    let assert_footprint = || {
        for tile in dressing::rock_footprint(center) {
            let cell = loaded
                .walk_at_with_cancel(tile, &|| false)
                .unwrap()
                .unwrap();
            assert!(!cell.passable, "rock at {center:?} covers {tile:?}");
            assert!(cell.node.is_none());
        }
    };
    assert_footprint();
    let packed_bytes = snapshot.heap_bytes();
    for _ in 0..2 * CHUNK_TILES * CHUNK_TILES {
        assert!(
            !loaded
                .walk_at_with_cancel(center, &|| false)
                .unwrap()
                .unwrap()
                .passable
        );
    }
    assert!(
        snapshot.heap_bytes() > packed_bytes,
        "the chunk was decoded"
    );
    assert_footprint();
    assert_eq!(loaded.walk_cache_usage(), (0, 0));
}
