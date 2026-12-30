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
fn a_map_cut_keeps_the_places_of_its_source() {
    let source = MapChunkGenerator::new([7; 32], 3, 256).with_world_latitudes();
    let cut = source
        .cut(aoe_core::TileRect::from_xywh(29, 17, 75, 47))
        .unwrap();
    let here = cut.coordinates_e7(TileCoord::new(2, 3));
    assert!(here.is_some());
    assert_eq!(here, source.coordinates_e7(TileCoord::new(31, 20)));
    assert_eq!(cut.coordinates_e7(TileCoord::new(75, 0)), None);
    assert_eq!(cut.has_biome_field(), source.has_biome_field());
}
