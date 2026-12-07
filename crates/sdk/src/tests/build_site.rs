use super::*;
use aoe_map::{
    CompactChunk, LandscapeResource, MapChunkGenerator, ObjectKind, ResourceKind, ResourceNode,
    ResourceVisualFamily, SurfaceKind, WaterKind,
};

/// Two flat, explored chunks side by side (tiles 64-127 by 64-95), with one
/// tree at `tree` and nothing else.
fn flat_with_tree(tree: TileCoord) -> World {
    flat_with_trees(&[(7, tree)])
}

/// The same chunks with a tree of id `id` at each tile.
fn flat_with_trees(trees: &[(u64, TileCoord)]) -> World {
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
        for &(id, tree) in trees.iter().filter(|(_, t)| t.x.div_euclid(32) == cx) {
            chunk.resources.push(LandscapeResource {
                node: ResourceNode {
                    id,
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

#[test]
fn explored_resources_match_the_fog_tile_by_tile() {
    // Map ids run row by row, as `aoe_map` makes them.
    let trees: Vec<_> = (64..96)
        .step_by(3)
        .flat_map(|y| (64..128).step_by(5).map(move |x| TileCoord::new(x, y)))
        .map(|t| (((t.y as u64) << 19) | ((t.x as u64) << 1), t))
        .collect();
    let mut world = flat_with_trees(&trees);
    // A later live window across the chunk edge that has not seen half of it.
    world.apply(M::FogState(FogState {
        revision: 1,
        tick: Tick(2),
        region: TileRect::from_xywh(90, 70, 12, 12),
        disabled: false,
        tiles: (0..144).map(|i| if i % 12 < 6 { 0 } else { 2 }).collect(),
        overview: Vec::new(),
    }));
    let expected: Vec<u64> = trees
        .iter()
        .filter(|(_, t)| world.visibility(*t) != Visibility::Unexplored)
        .map(|(id, _)| *id)
        .collect();
    let found: Vec<u64> = world.resources(None).iter().map(|n| n.id).collect();
    assert_eq!(found, expected);
    assert!(
        found.len() < trees.len(),
        "the live window hides some trees"
    );
}

#[test]
fn refused_sites_are_skipped_and_far_ones_ignored() {
    let kind = BuildingKind::House;
    let world = flat_with_trees(&[]);
    let near = TileCoord::new(80, 80);
    assert_eq!(world.find_build_site(kind, near, 2, 0, &[]), Some(near));
    // Thousands of refusals far away change nothing; the near one is skipped.
    let mut avoid: Vec<TileCoord> = (0..2000).map(|i| TileCoord::new(i, 5)).collect();
    assert_eq!(world.find_build_site(kind, near, 2, 0, &avoid), Some(near));
    avoid.push(near);
    let next = world.find_build_site(kind, near, 2, 0, &avoid);
    assert_eq!(next, Some(TileCoord::new(near.x - 1, near.y - 1)));
    // A refusal outside the searched square never hides the answer.
    assert_eq!(
        world.find_build_site(kind, near, 0, 0, &[TileCoord::new(near.x + 1, near.y)]),
        Some(near)
    );
}
