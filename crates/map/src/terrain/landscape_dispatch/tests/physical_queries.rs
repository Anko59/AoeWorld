use super::*;
use crate::ResourceOverlay;

#[test]
fn combined_pairs_preserve_resources_and_external_depleted_overlay_filtering() {
    for generator in [flat(1, 256), provider(None)] {
        let mut saw_node = false;
        let mut saw_empty = false;
        for y in 0..32 {
            for x in 0..32 {
                let tile = TileCoord::new(x, y);
                let old_tile = generator.tile_at_with_cancel(tile, &|| false).unwrap();
                let old_node = generator.object_at_with_cancel(tile, &|| false).unwrap();
                let pair = generator
                    .tile_and_node_with_cancel(tile, &|| false)
                    .unwrap();
                assert_eq!(pair, old_tile.map(|sample| (sample, old_node)));
                let (sample, node) = pair.unwrap();
                let mut overlay = ResourceOverlay::default();
                assert_eq!(
                    sample.passable && node.is_none_or(|node| !overlay.blocks_node(node)),
                    old_tile.unwrap().passable
                        && old_node.is_none_or(|node| !overlay.blocks_node(node))
                );
                if let Some(node) = node {
                    if !saw_node {
                        assert!(overlay.blocks_node(node));
                        overlay
                            .deplete(&generator, node.id, node.initial_amount)
                            .unwrap();
                        assert!(!overlay.blocks_node(node));
                        assert_eq!(
                            generator
                                .tile_and_node_with_cancel(tile, &|| false)
                                .unwrap(),
                            pair
                        );
                        assert!(sample.passable && !overlay.blocks_node(node));
                    }
                    saw_node = true;
                } else {
                    saw_empty = true;
                }
            }
        }
        assert!(saw_node && saw_empty);
    }
}
