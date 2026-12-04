use super::*;
use aoe_protocol::ConstructionState::{Complete, UnderConstruction};

#[test]
fn living_sites_and_foundations_show_in_the_far_view() {
    assert!(far_building_visible(1, Complete));
    assert!(far_building_visible(u16::MAX, Complete));
    assert!(!far_building_visible(0, Complete));
    // A foundation (hp 1) is a marker too; only the dead are hidden.
    assert!(far_building_visible(1, UnderConstruction));
    assert!(!far_building_visible(0, UnderConstruction));
}

#[test]
fn only_finished_roads_and_bridges_draw_as_far_view_crossings() {
    assert!(far_crossing_visible(1, Complete));
    assert!(!far_crossing_visible(1, UnderConstruction));
    assert!(!far_crossing_visible(0, Complete));
}

#[test]
fn far_bridge_follows_each_bend_and_coalesces_straight_deck_tiles() {
    use aoe_core::{BridgeSpan, TileCoord};
    use aoe_protocol::BuildingKind;

    let span = BridgeSpan::new(TileCoord::new(100, 111), TileCoord::new(110, 109)).unwrap();
    let mut runs = Vec::new();
    append_bridge_crossings(&mut runs, span);
    let kind = f64::from(BuildingKind::Bridge as u8);
    assert_eq!(
        runs.as_slice(),
        [
            [100.5, 111.5, 102.5, 111.5, kind],
            [102.5, 111.5, 103.5, 110.5, kind],
            [103.5, 110.5, 107.5, 110.5, kind],
            [107.5, 110.5, 108.5, 109.5, kind],
            [108.5, 109.5, 110.5, 109.5, kind],
        ]
        .as_flattened(),
    );
}

#[test]
fn dominant_kind_is_exact_only_for_a_complete_army_report_and_ties_use_kind_order() {
    use super::armies::ArmyKinds;
    use aoe_protocol::UnitKind::{Archer, Knight, Militia};
    let mut army = ArmyKinds::default();
    for kind in [Knight, Militia, Archer, Knight, Archer] {
        army.add(kind);
    }
    assert_eq!(army.complete_dominant(5), Some(Archer));
    assert_eq!(army.complete_dominant(6), None);
    assert_eq!(army.complete_dominant(4), None);
    army.add(Knight);
    assert_eq!(army.complete_dominant(6), Some(Knight));
    assert_eq!(ArmyKinds::default().complete_dominant(0), None);
}

#[test]
fn the_prepared_detail_view_is_the_first_sprite_zoom_at_any_viewport() {
    for viewport in [[1280.0, 720.0], [3840.0, 2160.0]] {
        let mut far = aoe_core::Camera::new([40.0, 60.0], viewport);
        far.zoom = 0.04;
        let near = detail_camera(far);
        assert_eq!(near.center, far.center);
        assert_eq!(lod_for_viewport(near.zoom, viewport), Lod::Sprites);
        assert_ne!(lod_for_viewport(near.zoom * 0.99, viewport), Lod::Sprites);
    }
}
