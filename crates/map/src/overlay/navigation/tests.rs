use super::*;
use crate::{Depletion, ObjectKind, ResourceKind};
use aoe_core::TileRect;
use std::sync::Arc;

#[test]
fn bridge_and_foundation_reservations_share_the_fixed_collision_capacity() {
    let mut overlay = ResourceOverlay::default();
    // Exercise admission at the logical cap without allocating sixteen
    // million tree entries. No runtime or physical-memory claim is made.
    overlay.navigation_state.snapshot.bridge_tiles = super::super::MAX_OBSTACLE_TILES as usize;
    assert_eq!(
        overlay.add_footprint(TileRect::from_xywh(1, 1, 1, 1)),
        Err(super::super::ResourceOverlayError::Capacity)
    );
    assert_eq!(
        overlay.add_bridge(
            aoe_core::BridgeSpan::new(TileCoord::new(1, 1), TileCoord::new(3, 1)).unwrap()
        ),
        Err(super::super::ResourceOverlayError::Capacity)
    );
    assert_eq!(
        overlay.bridge_tile_count() as u64,
        super::super::MAX_OBSTACLE_TILES
    );
}

fn tree(tile: TileCoord) -> ResourceNode {
    ResourceNode {
        id: ((tile.y as u64) << 19) | ((tile.x as u64) << 1),
        tile,
        kind: ResourceKind::Wood,
        object: ObjectKind::Tree,
        initial_amount: 100,
        visual_variant: 0,
    }
}

fn exhaust(overlay: &mut ResourceOverlay, node: ResourceNode) {
    overlay.apply_depletion(&Depletion {
        id: node.id,
        removed: node.initial_amount,
        added: 0,
        remaining: 0,
        became_nonblocking: true,
        revision: overlay.revision() + 1,
    });
}

#[test]
fn nonblocking_fish_remain_available_until_exhausted() {
    for object in [ObjectKind::ShoreFish, ObjectKind::DeepFish] {
        let mut overlay = ResourceOverlay::default();
        let node = ResourceNode {
            kind: ResourceKind::Food,
            object,
            ..tree(TileCoord::new(12, 12))
        };
        assert!(!overlay.blocks_node(node));
        assert!(overlay.resource_available(node));
        exhaust(&mut overlay, node);
        assert!(!overlay.blocks_node(node));
        assert!(!overlay.resource_available(node));
    }
}

#[test]
fn navigation_snapshots_share_unchanged_collision_chunks_without_resource_history() {
    let mut overlay = ResourceOverlay::default();
    // Model 180,000 exhausted historical trees without generating terrain.
    for index in 0..180_000 {
        let node = tree(TileCoord::new(index % 600, index / 600));
        overlay.remaining.insert(node.id, 0);
    }
    overlay.rebuild_navigation();
    let before = overlay.navigation_snapshot();
    assert!(Arc::ptr_eq(
        &before.navigation_state.snapshot.shards,
        &overlay.navigation_state.snapshot.shards
    ));
    assert_eq!(overlay.changed_count(), 180_000);
    assert!(before.remaining.is_empty());
    assert!(before.navigation_state.obstacles.is_empty());

    let node = tree(TileCoord::new(1_000, 1_000));
    assert!(before.blocks_node(node));
    exhaust(&mut overlay, node);
    let after = overlay.navigation_snapshot();
    assert_eq!(overlay.changed_count(), 180_001);
    assert!(after.remaining.is_empty());
    assert!(after.navigation_state.obstacles.is_empty());
    assert!(
        before.blocks_node(node),
        "retained searches pin old collision"
    );
    assert!(!after.blocks_node(node));
    assert!(!before.blocks_node(tree(TileCoord::new(10, 10))));
    assert!(!after.blocks_node(tree(TileCoord::new(10, 10))));

    let old = &before.navigation_state.snapshot;
    let new = &after.navigation_state.snapshot;
    assert!(Arc::ptr_eq(
        old.chunk((0, 0)).unwrap(),
        new.chunk((0, 0)).unwrap()
    ));
    assert_eq!(old.shards.len(), 64);
    assert_eq!(
        old.shards
            .iter()
            .zip(new.shards.iter())
            .filter(|(old, new)| Arc::ptr_eq(old, new))
            .count(),
        63,
        "a one-chunk refresh must retain every other shard"
    );
}

#[test]
fn navigation_snapshots_pin_building_and_starting_resource_collision() {
    let mut overlay = ResourceOverlay::default();
    let empty = overlay.navigation_snapshot();
    let building = TileCoord::new(40, 40);
    let footprint = TileRect::from_xywh(building.x, building.y, 1, 1);
    let starting = ResourceNode::starting(TileCoord::new(80, 80), ResourceKind::Wood).unwrap();
    overlay.add_footprint(footprint).unwrap();
    // Starting insertion normally validates terrain; this test isolates the
    // collision snapshot without generating an unrelated terrain fixture.
    overlay
        .remaining
        .insert(starting.id, starting.initial_amount);
    overlay.navigation_toggle(starting.tile, 3, starting.id);
    let occupied = overlay.navigation_snapshot();
    assert!(!empty.blocks_tile(building));
    assert!(!empty.blocks_tile(starting.tile));
    assert!(occupied.blocks_tile(building));
    assert!(occupied.blocks_tile(starting.tile));
    assert!(occupied.blocks_node(starting));
    assert!(occupied.remaining.is_empty());
    assert!(occupied.navigation_state.obstacles.is_empty());

    overlay.remove_footprint(footprint);
    exhaust(&mut overlay, starting);
    let cleared = overlay.navigation_snapshot();
    assert!(occupied.blocks_tile(building));
    assert!(occupied.blocks_tile(starting.tile));
    assert!(occupied.blocks_node(starting));
    assert!(!cleared.blocks_tile(building));
    assert!(!cleared.blocks_tile(starting.tile));
    assert!(!cleared.blocks_node(starting));
    assert!(cleared.remaining.is_empty());
}

#[test]
fn bridge_completion_requires_the_reserved_span_and_keeps_failed_attempts_atomic() {
    let rect = aoe_core::TileRect::from_xywh(7, 9, 6, 1);
    let span = aoe_core::BridgeSpan::new(rect.min, TileCoord::new(rect.max.x - 1, rect.max.y - 1))
        .unwrap();
    let gap = aoe_core::TileRect::from_xywh(9, 9, 1, 1);
    let mut overlay = super::super::ResourceOverlay::default();
    overlay.add_footprint(rect).unwrap();
    overlay.remove_footprint(gap);
    let before = overlay.clone();
    assert!(!overlay.complete_bridge(span));
    assert_eq!(overlay, before);
    overlay.add_footprint(gap).unwrap();
    assert!(overlay.complete_bridge(span));
    for x in 7..13 {
        let tile = aoe_core::TileCoord::new(x, 9);
        assert!(!overlay.blocks_tile(tile));
        assert_eq!(
            overlay.bridge_connections(tile),
            (8..12).contains(&x).then_some((1 << 3) | (1 << 5))
        );
    }
}

#[test]
fn collision_domains_and_pinned_snapshots_cross_chunk_edges() {
    let mut overlay = ResourceOverlay::default();
    let mut id = 0;
    for x in [-33, -1, 0, 31, 32, 64] {
        for y in [-1, 0, 31, 32] {
            let tile = TileCoord::new(x, y);
            overlay.navigation_toggle(tile, 1, 0);
            overlay.navigation_toggle(tile, 3, id);
            let pinned = overlay.navigation_snapshot();
            overlay.navigation_toggle(tile, 1, 0);
            assert!(
                overlay.blocks_tile(tile),
                "resource domain remains at {tile:?}"
            );
            overlay.navigation_toggle(tile, 3, id);
            assert!(!overlay.blocks_tile(tile));
            assert!(
                pinned.blocks_tile(tile),
                "pinned collision remains at {tile:?}"
            );
            id += 1;
        }
    }
}

#[test]
fn cached_collision_reads_follow_unique_and_shared_shard_writes() {
    let mut overlay = ResourceOverlay::default();
    let tile = TileCoord::new(17, 19);
    overlay.navigation_toggle(tile, 1, 0);
    assert!(overlay.blocks_tile(tile));
    overlay.navigation_toggle(tile, 1, 0);
    assert!(
        !overlay.blocks_tile(tile),
        "a uniquely owned shard changed after a cached read"
    );
    overlay.navigation_toggle(tile, 1, 0);
    let pinned = overlay.navigation_snapshot();
    assert!(pinned.blocks_tile(tile));
    overlay.navigation_toggle(tile, 1, 0);
    for _ in 0..8 {
        assert!(!overlay.blocks_tile(tile));
        assert!(pinned.blocks_tile(tile));
    }
    let mut depleted = ResourceOverlay::default();
    let node = tree(tile);
    depleted.navigation_toggle(tile, 3, node.id);
    depleted.navigation_toggle(tile, 3, node.id);
    let fresh = ResourceOverlay::default();
    assert_eq!(depleted.navigation_stamp(), fresh.navigation_stamp());
    for _ in 0..8 {
        assert!(!depleted.blocks_node(node));
        assert!(
            fresh.blocks_node(node),
            "equal stamps are not cache-owner identity"
        );
    }
}

#[test]
fn deck_windows_follow_an_oblique_span_across_four_chunks_and_snapshot_edits() {
    let mut overlay = ResourceOverlay::default();
    let span = aoe_core::BridgeSpan::new(TileCoord::new(27, 28), TileCoord::new(38, 38)).unwrap();
    overlay.add_bridge(span).unwrap();
    let pinned = overlay.navigation_snapshot();
    overlay.remove_bridge(span);
    for y in 25..42 {
        for x in 25..42 {
            let tile = TileCoord::new(x, y);
            assert_eq!(overlay.deck_window(tile), None);
            let masks = std::array::from_fn(|i| {
                let at = TileCoord::new(x + (i % 3) as i32 - 1, y + (i / 3) as i32 - 1);
                pinned.bridge_connections(at).unwrap_or_default()
            });
            let expected = (masks != [0; 9]).then_some(masks);
            assert_eq!(pinned.deck_window(tile), expected, "{tile:?}");
        }
    }
    assert!(pinned.deck_window(TileCoord::new(32, 32)).is_some());
}

#[test]
fn bridge_chunk_index_follows_decks_across_chunk_edges() {
    let mut overlay = ResourceOverlay::default();
    let span = aoe_core::BridgeSpan::new(TileCoord::new(28, 5), TileCoord::new(36, 5)).unwrap();
    overlay.add_bridge(span).unwrap();
    let snapshot = &overlay.navigation_state.snapshot;
    assert_eq!(snapshot.bridge_chunks.keys.as_slice(), &[(0, 0), (1, 0)]);
    assert!(snapshot.bridge_chunks.contains((1, 0)) && !snapshot.bridge_chunks.contains((2, 0)));
    for x in 29..36 {
        assert!(
            overlay.bridge_connections(TileCoord::new(x, 5)).is_some(),
            "{x}"
        );
    }
    assert!(overlay.bridge_in_chunk((1, 0)));
    assert!(
        overlay.bridge_near(TileCoord::new(30, 5)) && overlay.bridge_near(TileCoord::new(31, 32))
    );
    assert!(
        !overlay.bridge_near(TileCoord::new(30, 33)) && !overlay.bridge_near(TileCoord::new(66, 5))
    );
    assert!(!overlay.bridge_in_chunk((0, 1)));
    assert_eq!(overlay.bridge_connections(TileCoord::new(30, 6)), None);
    let steps: Vec<_> = overlay.deck_steps().map(|(a, b)| (a.x, b.x)).collect();
    let expected: Vec<_> = (29..36).flat_map(|x| [(x, x - 1), (x, x + 1)]).collect();
    assert_eq!(steps, expected);
    assert_ne!(overlay.bridge_stamp(), [0; 32]);
    overlay.add_footprint(span.footprint()).unwrap();
    let bridges = overlay.bridge_stamp();
    overlay.remove_footprint(span.footprint());
    assert_eq!(overlay.bridge_stamp(), bridges, "only bridges name it");
    overlay.remove_bridge(span);
    assert_eq!(overlay.bridge_stamp(), [0; 32]);
    assert!(
        overlay
            .navigation_state
            .snapshot
            .bridge_chunks
            .keys
            .is_empty()
    );
    assert_eq!(
        overlay.navigation_state.snapshot.bridge_chunks.filter,
        [0; 64]
    );
    assert_eq!(overlay.bridge_connections(TileCoord::new(30, 5)), None);
}

#[test]
fn portal_projection_ignores_distant_edits_and_tracks_each_side_of_a_corner() {
    let mut overlay = ResourceOverlay::default();
    let inside = TileRect::from_xywh(36, 36, 1, 1);
    overlay.add_footprint(inside).unwrap();
    let pinned = overlay.navigation_snapshot();
    let before = pinned.navigation_key((1, 1));
    assert_ne!(before, [0; 32]);
    assert_eq!(pinned.navigation_key((0, 0)), [0; 32]);
    let corner = TileRect::from_xywh(32, 32, 1, 1);
    overlay.add_footprint(corner).unwrap();
    for key in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        assert_ne!(overlay.navigation_key(key), pinned.navigation_key(key));
    }
    assert_eq!(overlay.navigation_key((2, 1)), [0; 32]);
    overlay.remove_footprint(corner);
    assert_eq!(overlay.navigation_key((1, 1)), before);
    assert_eq!(overlay.navigation_key((0, 0)), [0; 32]);
    overlay.remove_footprint(inside);
    assert_eq!(overlay.navigation_key((1, 1)), [0; 32]);
    assert_eq!(pinned.navigation_key((1, 1)), before);
}
