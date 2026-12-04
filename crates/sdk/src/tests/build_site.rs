use super::*;
use aoe_map::{
    CompactChunk, LandscapeResource, MapChunkGenerator, ObjectKind, ResourceKind, ResourceNode,
    ResourceVisualFamily, SurfaceKind, WaterKind,
};

/// Two flat, explored chunks side by side (tiles 64-127 by 64-95), with one
/// tree at `tree` and nothing else.
fn flat_with_tree(tree: TileCoord) -> World {
    let mut world = started();
    world.map_hash = Some([0; 32]);
    let generator = MapChunkGenerator::new([0; 32], 0, 200);
    for cx in [2, 3] {
        let mut chunk = generator
            .landscape_chunk_with_cancel(cx, 2, &|| false)
            .unwrap();
        chunk.resources.clear();
        chunk.decorations.clear();
        for sample in &mut chunk.tiles {
            sample.terrain.passable = true;
            sample.terrain.game_height_level = 0;
            sample.terrain.surface.corner_game_height_levels = [0; 4];
            sample.terrain.surface.kind = SurfaceKind::Plateau;
            sample.terrain.water = WaterKind::None;
        }
        if tree.x.div_euclid(32) == cx {
            chunk.resources.push(LandscapeResource {
                node: ResourceNode {
                    id: 7,
                    tile: tree,
                    kind: ResourceKind::Wood,
                    object: ObjectKind::Tree,
                    initial_amount: 100,
                    visual_variant: 0,
                },
                visual_family: ResourceVisualFamily::Broadleaf,
            });
        }
        world
            .insert_land_chunk(&CompactChunk::encode(&chunk).unwrap())
            .unwrap();
    }
    world.apply(M::FogState(FogState {
        revision: 1,
        tick: Tick(1),
        region: TileRect::from_xywh(64, 64, 64, 32),
        disabled: false,
        tiles: vec![2; 64 * 32],
        overview: Vec::new(),
    }));
    world
}

#[test]
fn a_tree_blocks_a_site_up_to_the_gap_including_across_a_chunk_edge() {
    let kind = BuildingKind::House;
    let (side, gap) = (kind.side(), 2);
    // The tree sits on the first column of the second chunk; the site's
    // grown footprint ends at x = origin + side + gap (exclusive).
    let tree = TileCoord::new(96, 80);
    let world = flat_with_tree(tree);
    let touching = TileCoord::new(tree.x - side - gap + 1, tree.y);
    let clear = TileCoord::new(tree.x - side - gap, tree.y);
    assert_eq!(world.find_build_site(kind, touching, 0, gap, &[]), None);
    assert_eq!(world.find_build_site(kind, clear, 0, gap, &[]), Some(clear));
    // From the far side the grown footprint starts at origin - gap.
    let behind = TileCoord::new(tree.x + gap, tree.y);
    let free_behind = TileCoord::new(tree.x + gap + 1, tree.y);
    assert_eq!(world.find_build_site(kind, behind, 0, gap, &[]), None);
    assert_eq!(
        world.find_build_site(kind, free_behind, 0, gap, &[]),
        Some(free_behind)
    );
    // A wider search walks out to the first ring the tree leaves free.
    assert_eq!(
        world.find_build_site(kind, touching, 3, gap, &[]),
        Some(TileCoord::new(touching.x - 1, touching.y - 1))
    );
}

#[test]
fn a_cut_tree_no_longer_blocks_a_site() {
    let kind = BuildingKind::House;
    let tree = TileCoord::new(80, 80);
    let mut world = flat_with_tree(tree);
    assert_eq!(world.find_build_site(kind, tree, 0, 0, &[]), None);
    world.apply(M::ResourceState(aoe_protocol::ResourceState {
        subscription_revision: 1,
        from_revision: Some(0),
        revision: 1,
        changes: vec![aoe_protocol::ResourceAmount {
            id: 7,
            remaining: 0,
        }],
        snapshot_page: None,
    }));
    assert_eq!(world.find_build_site(kind, tree, 0, 0, &[]), Some(tree));
}
