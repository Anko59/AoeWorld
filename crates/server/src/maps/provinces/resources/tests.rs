use super::*;
use aoe_core::TileCoord;
use aoe_map::MapChunkGenerator;
use std::{collections::BTreeMap, sync::Arc};

const CHUNKS: i32 = 5;

#[test]
fn the_chart_counts_every_node_of_the_prepared_map_once() {
    let terrain = MapChunkGenerator::new([7; 32], 11, 150);
    let (mut storage, mut records) = (Vec::new(), Vec::new());
    for (y, x) in (0..CHUNKS).flat_map(|y| (0..CHUNKS).map(move |x| (y, x))) {
        let chunk = terrain
            .prepare_static_navigation_chunk(x, y, &|| false)
            .expect("chunk");
        let start = storage.len();
        storage.extend(chunk.encode().expect("bytes"));
        records.push(start..storage.len());
    }
    let snapshot = NavigationSnapshot::from_storage(CHUNKS, Arc::new(storage), records, &|| false)
        .expect("snapshot");
    let mut expected = BTreeMap::<(u32, u32, u32), u32>::new();
    for (y, x) in (0..150).flat_map(|y| (0..150).map(move |x| (y, x))) {
        let (_, node) = terrain
            .tile_and_node_with_cancel(TileCoord::new(x, y), &|| false)
            .expect("tile")
            .expect("inside");
        let Some(node) = node else { continue };
        let (mut at, mut kind) = ([x as u32, y as u32], node.kind as u32);
        if matches!(node.object, ObjectKind::ShoreFish | ObjectKind::DeepFish) {
            kind = FISH;
        } else if node.kind == ResourceKind::Wood {
            at = at.map(|tile| tile / 8 * 8 + 4);
        }
        *expected.entry((kind, at[0], at[1])).or_default() += 1;
    }
    let bytes = chart(&snapshot, CHUNKS, &|| false).expect("chart");
    let mut found = BTreeMap::new();
    for row in bytes.as_chunks::<8>().0 {
        let word = |at: usize| u32::from_le_bytes([row[at], row[at + 1], row[at + 2], row[at + 3]]);
        let key = (word(0) & 7, word(0) >> 10, word(4));
        assert_eq!(found.insert(key, word(0) >> 3 & 127), None, "{key:?}");
    }
    assert!(found.keys().any(|key| key.0 == ResourceKind::Wood as u32));
    assert_eq!(found, expected);
    assert!(chart(&snapshot, CHUNKS, &|| true).is_none());
}
