use super::*;
use crate::ResourceNode;

fn resource() -> (MapChunkGenerator, ResourceNode) {
    super::super::tests::resource()
}

fn state() -> (MapChunkGenerator, ResourceNode, ResourceOverlay) {
    let (terrain, node) = resource();
    let mut overlay = ResourceOverlay::default();
    overlay
        .deplete(&terrain, node.id, 1)
        .expect("partial depletion");
    (terrain, node, overlay)
}

#[test]
fn snapshot_roundtrip_preserves_depletion_collision_and_future_revisions() {
    let (terrain, node, mut original) = state();
    assert!(original.has_changed_resource(node.tile));
    let bytes = serde_json::to_vec(&original.snapshot([1; 32])).expect("snapshot bytes");
    let snapshot = serde_json::from_slice(&bytes).expect("snapshot");
    let mut restored =
        ResourceOverlay::from_snapshot(&snapshot, [1; 32], &terrain, &|| false).expect("restore");
    assert_eq!(restored, original);
    assert_eq!(
        original.deplete(&terrain, node.id, u16::MAX),
        restored.deplete(&terrain, node.id, u16::MAX)
    );
    assert!(!restored.blocks_node(node));
    assert!(restored.has_changed_resource(node.tile));
    assert_eq!(restored, original);
}

#[test]
fn snapshot_rejects_wrong_map_schema_amount_order_and_impossible_revision() {
    let (terrain, node, overlay) = state();
    let snapshot = overlay.snapshot([1; 32]);
    assert_eq!(
        ResourceOverlay::from_snapshot(&snapshot, [2; 32], &terrain, &|| false),
        Err(ResourceOverlayError::WrongMap)
    );
    let mut corruptions = Vec::new();
    let mut invalid = snapshot.clone();
    invalid.schema_version += 1;
    corruptions.push(invalid);
    let mut invalid = snapshot.clone();
    invalid.changes[0].remaining = node.initial_amount;
    corruptions.push(invalid);
    let mut invalid = snapshot.clone();
    invalid.revision = 0;
    corruptions.push(invalid);
    let mut invalid = snapshot.clone();
    invalid.revision = 2;
    corruptions.push(invalid);
    let mut invalid = snapshot.clone();
    invalid.revision = 2;
    invalid.changes.push(invalid.changes[0]);
    corruptions.push(invalid);
    let mut invalid = snapshot.clone();
    invalid.changes.clear();
    corruptions.push(invalid);
    for invalid in corruptions {
        assert_eq!(
            ResourceOverlay::from_snapshot(&invalid, [1; 32], &terrain, &|| false),
            Err(ResourceOverlayError::InvalidSnapshot)
        );
    }
    let mut unknown = snapshot;
    unknown.changes[0].id = u64::MAX;
    assert_eq!(
        ResourceOverlay::from_snapshot(&unknown, [1; 32], &terrain, &|| false),
        Err(ResourceOverlayError::UnknownResource)
    );
    assert_eq!(overlay.revision(), 1);
}

#[test]
fn snapshot_deserialization_rejects_oversize_input_before_retaining_it() {
    let snapshot = ResourceOverlaySnapshot {
        replenished: 0,
        recovery_hz: aoe_core::REFERENCE_HZ,
        recovery: Vec::new(),
        schema_version: RESOURCE_OVERLAY_SCHEMA_VERSION,
        map_content_hash: [0; 32],
        revision: 0,
        changes: vec![
            ResourceChange {
                id: 0,
                remaining: 0
            };
            MAX_RESOURCE_OVERLAY_CHANGES + 1
        ],
    };
    let bytes = serde_json::to_vec(&snapshot).expect("oversize fixture");
    assert!(
        serde_json::from_slice::<ResourceOverlaySnapshot>(&bytes)
            .expect_err("bounded parser")
            .to_string()
            .contains("too many resource changes")
    );
}

#[test]
fn snapshot_deserialization_rejects_oversize_recovery() {
    let mut snapshot = ResourceOverlay::default().snapshot([0; 32]);
    snapshot.recovery = vec![(0, 0); MAX_RESOURCE_OVERLAY_CHANGES + 1];
    let bytes = serde_json::to_vec(&snapshot).expect("oversize fixture");
    assert!(
        serde_json::from_slice::<ResourceOverlaySnapshot>(&bytes)
            .expect_err("bounded parser")
            .to_string()
            .contains("too many resource changes")
    );
}

#[test]
fn capacity_and_revision_failures_never_partially_deplete() {
    let (terrain, node) = resource();
    let mut overlay = ResourceOverlay::default();
    // Fill private state with unique sentinel IDs to test the entry bound
    // without searching a large procedural world for thousands of resources.
    for id in 0..MAX_RESOURCE_OVERLAY_CHANGES as u64 {
        overlay.remaining.insert((1 << 63) | id, 0);
    }
    let before = overlay.clone();
    assert_eq!(
        overlay.deplete(&terrain, node.id, 1),
        Err(ResourceOverlayError::Capacity)
    );
    assert_eq!(overlay, before);
    assert_eq!(
        overlay
            .deplete(&terrain, node.id, 0)
            .expect("no-op")
            .removed,
        0
    );
    let mut exhausted = ResourceOverlay {
        revision: u64::MAX,
        ..ResourceOverlay::default()
    };
    let before = exhausted.clone();
    assert_eq!(
        exhausted.deplete(&terrain, node.id, 1),
        Err(ResourceOverlayError::RevisionExhausted)
    );
    assert_eq!(exhausted, before);
}

#[test]
fn renewed_wood_restores_its_collision_and_revision() {
    let (terrain, _, mut overlay) = state();
    let tree = (0..4)
        .flat_map(|y| (0..4).map(move |x| (x, y)))
        .flat_map(|(x, y)| terrain.chunk(x, y).unwrap().resources)
        .find(|node| node.object == crate::ObjectKind::Tree)
        .unwrap();
    overlay
        .deplete(&terrain, tree.id, tree.initial_amount)
        .unwrap();
    assert!(!overlay.blocks_node(tree));
    let open_ground = overlay.navigation_snapshot();
    let growth = overlay
        .plan_regeneration(tree, tree.initial_amount)
        .unwrap()
        .unwrap();
    overlay.apply_depletion(&growth);
    assert_eq!(growth.added, tree.initial_amount);
    assert!(overlay.has_changed_resource(tree.tile));
    assert!(overlay.blocks_node(tree));
    assert!(!overlay.navigation_preserves_walkability(&open_ground));
    let saved = overlay.snapshot([1; 32]);
    let restored = ResourceOverlay::from_snapshot(&saved, [1; 32], &terrain, &|| false).unwrap();
    assert!(restored.blocks_node(tree));
    assert!(restored.has_changed_resource(tree.tile));
    assert_eq!(restored.revision(), growth.revision);
}
