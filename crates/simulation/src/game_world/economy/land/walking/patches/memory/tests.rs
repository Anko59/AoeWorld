use super::*;
use aoe_core::TileCoord;

#[test]
fn shared_claims_count_their_geography_once_without_building_clearings() {
    let key = TileCoord::new(1, 2);
    let patch = |key| Patch {
        key,
        data: Arc::new(PatchData {
            tiles: Box::new([key]),
            wood: true,
            clearings: Default::default(),
            tree_ids: Default::default(),
        }),
    };
    let first = patch(key);
    let mut geography = Geography::default();
    geography.record(&first);
    let once = geography.bytes;
    assert!(once >= size_of::<PatchData>() + size_of::<TileCoord>());
    geography.claims(&[Claim {
        patch: first.clone(),
        cost: 0,
    }]);
    assert_eq!(geography.bytes, once);
    assert!(first.data.clearings.get().is_none());
    assert!(first.data.tree_ids.get().is_none());
    // Rebuilding a retired catalog may allocate a second copy for this key.
    geography.record(&patch(key));
    assert_eq!(geography.bytes, 2 * once);
}
