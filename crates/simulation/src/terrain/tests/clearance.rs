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

#[test]
fn an_edit_inside_the_next_padded_page_invalidates_both_sides_of_the_seam() {
    let mut w = world();
    let kind = UnitKind::Militia;
    let left = TileCoord::new(71, 66);
    let right = TileCoord::new(72, 66);
    let clear = |w: &GameWorld| [left, right].map(|tile| w.static_clearance(kind, tile));
    assert_eq!(clear(&w), [15, 15]);
    let id = w
        .insert_building(
            PlayerId(0),
            BuildingKind::House,
            TileRect::from_xywh(76, 66, 2, 2),
            true,
        )
        .unwrap();
    assert_eq!(clear(&w), [9, 7]);
    w.remove_building(id);
    assert_eq!(clear(&w), [15, 15]);
}
