use super::*;

#[test]
fn finished_terrain_requests_leave_no_request_history() {
    let mut catalog = ResourceCatalog::default();
    for x in 0..256 {
        let wanted = [(x, 0)];
        assert_eq!(catalog.take_wanted(&wanted, 1), wanted);
        let chunk = CompactChunk::encode(&LandscapeChunk {
            x,
            y: 0,
            tiles: Vec::new(),
            resources: Vec::new(),
            decorations: Vec::new(),
        })
        .unwrap();
        catalog.insert(&chunk).unwrap();
        assert!(catalog.take_wanted(&wanted, 1).is_empty());
    }
    assert_eq!(catalog.loaded_chunks(), 256);
    assert!(catalog.requested.is_empty());
}

#[test]
fn reading_the_same_observation_shares_immutable_ground() {
    let chunk = LandscapeChunk {
        x: 2,
        y: 3,
        tiles: Vec::new(),
        resources: Vec::new(),
        decorations: Vec::new(),
    };
    let observation = TerrainObservation::from_landscape(&chunk);
    let mut first = ResourceCatalog::default();
    let mut second = ResourceCatalog::default();
    first.insert_observation(&observation);
    second.insert_observation(&observation);
    assert!(std::ptr::eq(
        first.ground_chunk((2, 3)).unwrap(),
        second.ground_chunk((2, 3)).unwrap()
    ));
}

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
