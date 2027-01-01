use super::*;

#[test]
fn prepared_ground_and_nodes_equal_the_public_wire_including_partial_edges() {
    let terrain = aoe_map::MapChunkGenerator::new([7; 32], 11, 77);
    let side = 3;
    let mut bytes = Vec::new();
    let mut records = Vec::new();
    for y in 0..side {
        for x in 0..side {
            let chunk = terrain
                .prepare_static_navigation_chunk(x, y, &|| false)
                .unwrap();
            let start = bytes.len();
            bytes.extend(chunk.encode().unwrap());
            records.push(start..bytes.len());
        }
    }
    let snapshot =
        aoe_map::NavigationSnapshot::from_storage(side, Arc::new(bytes), records, &|| false)
            .unwrap();
    let mut resources = 0;
    for y in 0..side {
        for x in 0..side {
            let scene = terrain
                .landscape_chunk_with_cancel(x, y, &|| false)
                .unwrap();
            resources += scene.resources.len();
            let wire = CompactChunk::encode(&scene).unwrap();
            let expected = TerrainObservation::from_landscape(&wire.decode().unwrap());
            let actual = TerrainObservation::from_snapshot(&snapshot, (x, y)).unwrap();
            assert_eq!(actual, expected, "chunk ({x}, {y})");
        }
    }
    assert!(resources > 0);
    assert!(TerrainObservation::from_snapshot(&snapshot, (side, 0)).is_none());
}

#[test]
fn direct_chunk_queries_preserve_order_across_replacements_and_sparse_ranges() {
    let terrain = aoe_map::MapChunkGenerator::new([7; 32], 11, 77);
    let mut catalog = ResourceCatalog::default();
    for x in (0..3).rev() {
        for y in (0..3).rev() {
            let scene = terrain
                .landscape_chunk_with_cancel(x, y, &|| false)
                .unwrap();
            let observation = Arc::new(TerrainObservation::from_landscape(&scene));
            catalog.insert_observation(observation.clone());
            assert!(Arc::ptr_eq(&catalog.by_chunk[&(x, y)], &observation));
            assert!(Arc::ptr_eq(&catalog.chunks[&(x, y)], &observation));
        }
    }
    let replacement = aoe_map::MapChunkGenerator::new([8; 32], 12, 77)
        .landscape_chunk_with_cancel(0, 0, &|| false)
        .unwrap();
    catalog.insert_observation(Arc::new(TerrainObservation::from_landscape(&replacement)));
    assert!(Arc::ptr_eq(
        &catalog.by_chunk[&(0, 0)],
        &catalog.chunks[&(0, 0)]
    ));
    for area in [
        None,
        Some(TileRect::from_xywh(31, 31, 2, 2)),
        Some(TileRect::from_xywh(-32, -32, 256, 256)),
        Some(TileRect::from_xywh(0, 0, 257, 257)),
    ] {
        let expected = chunks_in(&catalog.chunks, area)
            .flat_map(|chunk| chunk.nodes.matching(None))
            .collect::<Vec<_>>();
        assert_eq!(catalog.nodes(None, area).collect::<Vec<_>>(), expected);
    }
}
