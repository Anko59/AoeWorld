//! Occupancy agrees with exact footprints, including nonblocking structures.
use super::*;
#[test]
fn bridge_construction_rejects_dry_interior_before_composing_ground() {
    use crate::game_world::economy::bridge::work;

    let mut w = river_width(true, 30..34);
    clear_nodes(&mut w, TileRect::from_xywh(26, 16, 12, 12));
    let (from, far_bank) = (TileCoord::new(29, 20), TileCoord::new(34, 20));
    work::take();
    assert!(!w.bridge_site_valid(PlayerId(0), from, TileCoord::new(35, 20)));
    assert_eq!(work::take().ground_reads, 0);

    assert!(w.bridge_site_valid(PlayerId(0), from, far_bank));
    assert_eq!(work::take().ground_reads, 6);
}

#[test]
fn public_roads_block_bridge_placement_and_planned_roads_reserve_only_for_the_owner() {
    let mut w = river_width(true, 30..34);
    clear_nodes(&mut w, TileRect::from_xywh(26, 16, 12, 12));
    let (from, to) = (TileCoord::new(29, 20), TileCoord::new(34, 20));
    assert!(w.bridge_site_valid(PlayerId(0), from, to));
    for complete in [false, true] {
        let id = w
            .insert_building(
                PlayerId(1),
                BuildingKind::Road,
                TileRect::from_xywh(29, 20, 1, 1),
                complete,
            )
            .unwrap();
        assert_eq!(w.bridge_site_valid(PlayerId(0), from, to), !complete);
        assert!(!w.bridge_site_valid(PlayerId(1), from, to));
        w.remove_building(id);
        assert!(w.bridge_site_valid(PlayerId(0), from, to));
    }
}
