use super::*;

#[test]
fn map_cut_rebases_partial_chunks_water_and_resources() {
    let source = MapChunkGenerator::new([7; 32], 3, 256);
    let rect = aoe_core::TileRect::from_xywh(29, 17, 75, 47);
    let cut = source.cut(rect).unwrap();
    let mut nodes = 0;
    for y in 0..3 {
        for x in 0..3 {
            let chunk = cut.landscape_chunk_with_cancel(x, y, &|| false).unwrap();
            for tile in chunk.tiles {
                let p = tile.tile;
                let original = TileCoord::new(p.x + 29, p.y + 17);
                assert!(rect.contains(original));
                assert_eq!(Some(tile.terrain), source.tile_at(original));
                assert_eq!(Some(tile.terrain), cut.tile_at(p));
                assert_eq!(
                    Some(tile.terrain.water),
                    cut.water_at_with_cancel(p, &|| false).unwrap()
                );
            }
            for resource in chunk.resources {
                nodes += 1;
                assert_eq!(Some(resource.node), cut.resource_by_id(resource.node.id));
            }
        }
    }
    assert!(nodes > 0);
    for p in [TileCoord::new(0, 47), TileCoord::new(75, 0)] {
        assert_eq!(cut.tile_at(p), None);
        assert_eq!(cut.water_at_with_cancel(p, &|| false).unwrap(), None);
        assert!(cut.walk_at_with_cancel(p, &|| false).unwrap().is_none());
    }
}

#[test]
fn map_cut_explicit_evaluation_uses_source_and_rectangular_bounds() {
    let source = MapChunkGenerator::new([7; 32], 3, 256);
    let rect = aoe_core::TileRect::from_xywh(29, 17, 75, 47);
    let cut = source.cut(rect).unwrap();
    let chunk = |y| {
        cut.evaluate_landscape_chunk_with_cancel(
            2,
            y,
            &|p, t| {
                assert!(p.x >= 0 && p.x < 75 && p.y >= 0 && p.y < 47);
                default_policy(p, t)
            },
            &|_| Reservations::default(),
            &|| false,
        )
        .unwrap()
    };
    assert!(chunk(2).is_none());
    let partial = chunk(1).unwrap();
    assert_eq!(partial.tiles.len(), 11 * 15);
    let policy = default_policy(rect.min, source.tile_at(rect.min).unwrap());
    let sample = |g: &MapChunkGenerator, p| {
        g.evaluate_landscape_with_cancel(p, policy, &|q| g.landscape_reservations_at(q), &|| false)
            .unwrap()
    };
    assert!(sample(&cut, TileCoord::new(0, 47)).is_none());
    assert_eq!(
        sample(&cut, TileCoord::new(0, 0)),
        sample(&source, rect.min)
    );
}

#[test]
fn a_starting_tree_on_a_cut_is_accepted_as_a_starting_resource() {
    let source = MapChunkGenerator::new([7; 32], 3, 256);
    let cut = source
        .cut(aoe_core::TileRect::from_xywh(29, 17, 75, 47))
        .unwrap();
    let free = (0..47)
        .flat_map(|y| (0..75).map(move |x| TileCoord::new(x, y)))
        .find(|&p| {
            cut.tile_and_node_with_cancel(p, &|| false)
                .unwrap()
                .is_some_and(|(tile, object)| tile.passable && object.is_none())
        })
        .unwrap();
    let tree = cut.starting_tree_at(free).unwrap().unwrap();
    assert_eq!(tree.tile, free);
    assert!(tree.starting_visual_family().is_tree());
    let mut overlay = crate::ResourceOverlay::default();
    overlay.insert_starting_resource(&cut, tree).unwrap();
    assert_eq!(overlay.starting_nodes().collect::<Vec<_>>(), [tree]);
}
