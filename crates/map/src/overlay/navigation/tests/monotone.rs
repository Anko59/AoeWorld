use super::*;

#[test]
fn depleted_resources_only_open_ground_and_snapshot_regrowth_invalidates() {
    let old = ResourceOverlay::default();
    let mut depleted = old.clone();
    depleted.navigation_toggle(TileCoord::new(20, 20), 2, 77);
    assert!(depleted.navigation_preserves_walkability(&old));
    assert!(!old.navigation_preserves_walkability(&depleted));
}
