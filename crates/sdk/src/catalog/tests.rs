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
