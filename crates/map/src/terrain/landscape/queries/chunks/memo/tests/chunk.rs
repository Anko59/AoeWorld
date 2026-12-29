use super::*;

#[test]
fn production_chunk_matches_standalone_point_bytes_with_bounded_source_work() {
    let (generator, source) = generator(None);
    let chunk = generator
        .landscape_chunk_with_cancel(1, 1, &|| false)
        .unwrap();
    let chunk_calls = source.calls.load(Ordering::Relaxed);
    assert!(chunk_calls <= 36 * 36 * 20, "{chunk_calls}");
    let mut reference = LandscapeChunk {
        x: 1,
        y: 1,
        tiles: Vec::new(),
        resources: Vec::new(),
        decorations: Vec::new(),
    };
    for y in 32..64 {
        for x in 32..64 {
            let point = generator
                .landscape_point_with_cancel(TileCoord::new(x, y), &|| false)
                .unwrap()
                .unwrap();
            reference.tiles.push(point.tile);
            if let Some(resource) = point.resource {
                reference.resources.push(resource);
            }
            if let Some(decoration) = point.decoration {
                reference.decorations.push(decoration);
            }
        }
    }
    let standalone_calls = source.calls.load(Ordering::Relaxed) - chunk_calls;
    // Default points share one thread's tagged tables, so a chunk's worth of
    // points reads each source tile once, like the chunk halo.
    assert!(
        standalone_calls <= chunk_calls,
        "point={standalone_calls} chunk={chunk_calls}"
    );
    assert_eq!(
        crate::CompactChunk::encode(&chunk).unwrap(),
        crate::CompactChunk::encode(&reference).unwrap()
    );
}
