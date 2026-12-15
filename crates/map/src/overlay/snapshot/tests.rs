use super::*;
use crate::{
    EnvironmentPage, EnvironmentPageKey, EnvironmentPageProvider, FieldPyramid,
    PreparedEnvironment, PyramidLevel, Ratio, ResourceNode,
};
use std::sync::Arc;

fn resource() -> (MapChunkGenerator, ResourceNode) {
    super::super::tests::resource()
}

#[test]
fn indexed_starting_collision_preserves_kinds_depletion_and_buildings() {
    let (terrain, _) = resource();
    let tile = (0..128)
        .flat_map(|y| (0..128).map(move |x| aoe_core::TileCoord::new(x, y)))
        .find(|tile| {
            terrain.object_at(*tile).is_none() && terrain.tile_at(*tile).is_some_and(|t| t.passable)
        })
        .unwrap();
    let mut buildings = ResourceOverlay::default();
    buildings
        .add_footprint(aoe_core::TileRect::new(
            tile,
            aoe_core::TileCoord::new(tile.x + 1, tile.y + 1),
        ))
        .unwrap();
    assert!(buildings.blocks_tile(tile));
    for kind in [
        crate::ResourceKind::Food,
        crate::ResourceKind::Wood,
        crate::ResourceKind::Gold,
        crate::ResourceKind::Stone,
    ] {
        let mut overlay = ResourceOverlay::default();
        let node = ResourceNode::starting(tile, kind).unwrap();
        if kind == crate::ResourceKind::Gold {
            assert_eq!(node.initial_amount, 3_200);
        }
        assert!(!overlay.has_changed_resource(tile));
        overlay.insert_starting_resource(&terrain, node).unwrap();
        assert!(overlay.has_changed_resource(tile));
        assert!(overlay.blocks_tile(tile));
        overlay.deplete(&terrain, node.id, u16::MAX).unwrap();
        assert!(overlay.has_changed_resource(tile));
        assert!(!overlay.blocks_tile(tile));
        let restored =
            ResourceOverlay::from_snapshot(&overlay.snapshot([4; 32]), [4; 32], &terrain, &|| {
                false
            })
            .unwrap();
        assert!(!restored.blocks_tile(tile));
        assert!(restored.has_changed_resource(tile));
        assert_eq!(overlay.starting_count, 1);
        assert_eq!(restored.starting_count, 1);
        for (dx, dy) in [(1, 0), (0, 1), (8, 0), (0, 8)] {
            let absent = aoe_core::TileCoord::new(tile.x ^ dx, tile.y ^ dy);
            assert!(!restored.has_changed_resource(absent));
        }
        assert_eq!(restored.starting_nodes().collect::<Vec<_>>(), vec![node]);
    }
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

#[derive(Debug)]
struct Unavailable;
impl EnvironmentPageProvider for Unavailable {
    fn page(
        &self,
        _: EnvironmentPageKey,
        _: &dyn Fn() -> bool,
    ) -> Result<Arc<EnvironmentPage>, EnvironmentPageError> {
        Err(EnvironmentPageError::Unavailable)
    }
}

#[test]
fn restore_and_deplete_keep_provider_errors_and_cancellation_distinct() {
    let (terrain, node, overlay) = state();
    let environment = PreparedEnvironment {
        samples_per_axis: 2,
        geographic_millimeters_per_sample: 1_000,
        page_samples: crate::ENVIRONMENT_PAGE_SAMPLES,
        elevation: FieldPyramid {
            levels: vec![
                PyramidLevel {
                    samples_per_axis: 2,
                    ordered_page_root: [1; 32],
                },
                PyramidLevel {
                    samples_per_axis: 1,
                    ordered_page_root: [2; 32],
                },
            ],
        },
        water: None,
        vegetation: None,
        historical_land_use: None,

        hydrology_evidence: None,
    };
    let unavailable = terrain
        .with_page_provider(
            Ratio::new(1, 1).expect("ratio"),
            environment,
            Arc::new(Unavailable),
        )
        .expect("provider");
    let snapshot = overlay.snapshot([1; 32]);
    assert_eq!(
        ResourceOverlay::from_snapshot(&snapshot, [1; 32], &unavailable, &|| false),
        Err(ResourceOverlayError::Environment(
            EnvironmentPageError::Unavailable
        ))
    );
    assert_eq!(
        ResourceOverlay::from_snapshot(&snapshot, [1; 32], &unavailable, &|| true),
        Err(ResourceOverlayError::Environment(
            EnvironmentPageError::Cancelled
        ))
    );
    let mut empty = ResourceOverlay::default();
    assert_eq!(
        empty.deplete(&unavailable, node.id, 1),
        Err(ResourceOverlayError::Environment(
            EnvironmentPageError::Unavailable
        ))
    );
    assert_eq!(empty, ResourceOverlay::default());
}

#[test]
fn a_starting_node_on_water_invalidates_the_snapshot() {
    let (terrain, _) = resource();
    let tiles = || (0..128).flat_map(|y| (0..128).map(move |x| aoe_core::TileCoord::new(x, y)));
    let dry = tiles()
        .find(|t| {
            terrain.object_at(*t).is_none() && terrain.tile_at(*t).is_some_and(|t| t.passable)
        })
        .unwrap();
    let wet = tiles()
        .find(|t| terrain.tile_at(*t).is_some_and(|t| !t.passable))
        .unwrap();
    let kind = crate::ResourceKind::Gold;
    let mut overlay = ResourceOverlay::default();
    overlay
        .insert_starting_resource(&terrain, ResourceNode::starting(dry, kind).unwrap())
        .unwrap();
    let mut snapshot = overlay.snapshot([4; 32]);
    snapshot.changes[0].id = ResourceNode::starting(wet, kind).unwrap().id;
    assert_eq!(
        ResourceOverlay::from_snapshot(&snapshot, [4; 32], &terrain, &|| false),
        Err(ResourceOverlayError::InvalidSnapshot)
    );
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

#[test]
fn starting_records_keep_identity_order_in_local_and_cross_chunk_queries() {
    use crate::{ResourceKind, ResourceVisualFamily};
    use aoe_core::TileCoord;
    let mut overlay = ResourceOverlay::default();
    for x in [65, 33, 32, 31, 1] {
        for y in [63, 32, 31, 1] {
            let at = TileCoord::new(x, y);
            for kind in [
                ResourceKind::Wood,
                ResourceKind::Gold,
                ResourceKind::Stone,
                ResourceKind::Food,
            ] {
                let node = ResourceNode::starting(at, kind).unwrap();
                overlay.store_amount(node.id, node.initial_amount);
                overlay.store_amount(node.id, 0);
            }
            let tree = ResourceNode::starting_tree(at, ResourceVisualFamily::Conifer).unwrap();
            overlay.store_amount(tree.id, 0);
        }
    }
    for (x, y, w, h) in [
        (0, 0, 31, 31),
        (32, 32, 1, 1),
        (32, 33, 0, 0),
        (31, 31, 35, 32),
        (8, 20, 7, 30),
        (-100, -1, 200, 70),
        (1, 1, -1, 4),
        (92, 91, 9, 7),
    ] {
        let min = TileCoord::new(x, y);
        let max = TileCoord::new(x + w, y + h);
        let actual: Vec<_> = overlay.starting_nodes_in(min, max).collect();
        let wanted: Vec<_> = overlay
            .starting_nodes()
            .filter(|n| (x..=x + w).contains(&n.tile.x) && (y..=y + h).contains(&n.tile.y))
            .collect();
        assert_eq!(actual, wanted);
    }
    assert!(
        overlay
            .navigation_snapshot()
            .starting_nodes_in(TileCoord::new(0, 0), TileCoord::new(100, 100))
            .next()
            .is_none()
    );
}
