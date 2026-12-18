use super::*;

#[test]
fn dense_snapshot_resources_fit_the_resident_chunk_budget_and_roundtrip() {
    let nodes: Vec<_> = (0..grid::CELLS)
        .map(|at| {
            let node = crate::ResourceNode {
                id: at as u64 * 17,
                tile: grid::tile((0, 0), at),
                kind: [
                    crate::ResourceKind::Food,
                    crate::ResourceKind::Wood,
                    crate::ResourceKind::Gold,
                    crate::ResourceKind::Stone,
                ][at % 4],
                object: [
                    crate::ObjectKind::Tree,
                    crate::ObjectKind::ForageBush,
                    crate::ObjectKind::GoldDeposit,
                    crate::ObjectKind::StoneDeposit,
                    crate::ObjectKind::Decoration,
                    crate::ObjectKind::ShoreFish,
                    crate::ObjectKind::DeepFish,
                ][at % 7],
                initial_amount: 100,
                visual_variant: (at % 7) as u8,
            };
            (at as u16, node)
        })
        .collect();
    let stored = chunk(nodes.clone(), vec![(grid::CELLS as u16, 1)], 1);
    let bytes = stored.encode().unwrap();
    let chunk = NavigationChunk::decode(&bytes).unwrap();
    // A France snapshot has 23 million resource nodes. Retaining each node's
    // redundant global tile coordinate would add hundreds of MiB per world.
    assert!(chunk.retained_bytes() <= 24 * 1024);
    assert_eq!(
        chunk.encode().unwrap(),
        bytes,
        "storage format stays identical"
    );
    for (at, node) in nodes {
        assert_eq!(chunk.cell(at as usize).unwrap().node, Some(node));
    }
}

#[test]
fn sparse_component_runs_keep_compact_resident_labels() {
    let labels: Vec<_> = (1..=32).map(|band| (band * 32, band % 2 + 1)).collect();
    let stored = chunk(Vec::new(), labels, 2);
    let bytes = stored.encode().unwrap();
    let chunk = NavigationChunk::decode(&bytes).unwrap();
    // Large maps have hundreds of thousands of mostly uniform chunks. The
    // stored runs must not become a permanent 2 KiB tile array in each one.
    assert!(chunk.retained_bytes() <= 1024);
    assert_eq!(chunk.encode().unwrap(), bytes);
    for at in 0..grid::CELLS {
        assert_eq!(chunk.graph.label(at), ((at / 32 + 1) % 2 + 1) as u16);
    }
}

fn chunk(
    nodes: Vec<(u16, crate::ResourceNode)>,
    labels: Vec<(u16, u16)>,
    components: u16,
) -> NavigationChunk {
    let mut cells = Box::new([0; grid::CELLS]);
    let mut start = 0;
    for (end, label) in labels {
        cells[start..usize::from(end)].fill(label);
        start = usize::from(end);
    }
    let costs = OnceLock::new();
    costs.set(Vec::new()).unwrap();
    NavigationChunk {
        key: (0, 0),
        runs: vec![WalkRun {
            end: grid::CELLS as u16,
            flags: 7,
            height: 0,
        }]
        .into_boxed_slice(),
        nodes: nodes
            .into_iter()
            .map(|(at, node)| PackedNode::new(at, node))
            .collect(),
        water: vec![super::water::WaterRun {
            end: grid::CELLS as u16,
            label: 0,
            kind: 0,
        }]
        .into_boxed_slice(),
        water_components: 0,
        graph: Arc::new(ChunkPortals {
            portals: Vec::new(),
            costs,
            labels: grid::Labels::Tiles(cells),
            components,
            links: Vec::new(),
            packed: None,
            steps: OnceLock::new(),
        }),
        packed: None,
    }
}

#[test]
fn decoded_static_chunks_answer_every_tile_as_the_packed_view() {
    let nodes: Vec<_> = (0..grid::CELLS)
        .step_by(3)
        .map(|at| {
            let node = crate::ResourceNode {
                id: at as u64 * 31,
                tile: grid::tile((0, 0), at),
                kind: crate::ResourceKind::Wood,
                object: crate::ObjectKind::Tree,
                initial_amount: at as u16,
                visual_variant: (at % 5) as u8,
            };
            (at as u16, node)
        })
        .collect();
    let mut stored = chunk(nodes, vec![(grid::CELLS as u16, 1)], 1);
    // Absent cells, every flag combination and negative heights.
    stored.runs = (0..16u16)
        .map(|n| WalkRun {
            end: (n + 1) * 64,
            flags: if n % 5 == 0 {
                0
            } else {
                1 | (n as u8 % 8) << 1
            },
            height: n as i16 - 8,
        })
        .collect();
    let bytes = stored.encode().unwrap();
    let decoded = super::decoded::Decoded::new(1);
    let view = packed::View::new(&bytes);
    let packed = |at| view.cell(at);
    assert_eq!(
        view.cells(),
        (0..grid::CELLS).map(packed).collect::<Vec<_>>()
    );
    for (x, y, w, h) in [
        (0, 0, 31, 31),
        (0, 0, 7, 7),
        (8, 8, 7, 7),
        (24, 24, 7, 7),
        (0, 7, 0, 20),
        (31, 31, 0, 0),
    ] {
        let min = TileCoord::new(x, y);
        let max = TileCoord::new(x + w, y + h);
        let expected = (0..grid::CELLS)
            .filter_map(|i| packed(i)?.node)
            .filter(|n| (x..=x + w).contains(&n.tile.x) && (y..=y + h).contains(&n.tile.y))
            .collect::<Vec<_>>();
        assert_eq!(view.resources(min, max), expected);
        assert_eq!(stored.resources(min, max), expected);
        assert_eq!(
            NavigationChunk::decode(&bytes).unwrap().resources(min, max),
            expected
        );
    }
    // The first passes read packed bytes until the chunk is decoded.
    for _ in 0..3 {
        for at in 0..grid::CELLS {
            assert_eq!(
                decoded.cell(0, || packed::View::new(&bytes), at),
                packed(at),
                "{at}"
            );
        }
    }
    assert!(
        decoded.heap_bytes() > 4 * grid::CELLS,
        "the chunk was decoded"
    );
}

#[test]
fn first_component_tile_matches_dense_order_across_run_boundaries() {
    let source = chunk(
        Vec::new(),
        vec![(1, 2), (513, 0), (600, 1), (1023, 2), (1024, 3)],
        3,
    );
    let packed = NavigationChunk::decode(&source.encode().unwrap()).unwrap();
    for label in 0..=4 {
        let expected = (0..grid::CELLS).find(|&at| source.graph.label(at) == label);
        assert_eq!(source.graph.first_tile(label), expected);
        assert_eq!(packed.graph.first_tile(label), expected);
    }
}
