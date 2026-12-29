use super::*;

#[test]
fn clearance_building_updates_cached_neighbour_chunk_and_removal_restores_it() {
    let mut w = world();
    let p = TileCoord::new(63, 64);
    assert_eq!(w.static_clearance(UnitKind::Militia, p), 15);
    let building = w
        .insert_building(
            PlayerId(0),
            BuildingKind::House,
            TileRect::from_xywh(64, 64, 2, 2),
            true,
        )
        .unwrap();
    assert_eq!(w.static_clearance(UnitKind::Militia, p), 1);
    assert_eq!(
        w.static_clearance(UnitKind::Militia, TileCoord::new(64, 64)),
        0
    );
    w.remove_building(building);
    assert_eq!(w.static_clearance(UnitKind::Militia, p), 15);
}
