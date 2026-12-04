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
