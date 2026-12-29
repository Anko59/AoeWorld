use super::*;
use crate::{Depletion, ResourceKind};
use aoe_core::TileRect;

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
