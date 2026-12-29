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
    let mut wood = Vec::new();
    append_bridge_crossings(
        &mut wood,
        BridgeSpan {
            wooden: true,
            ..span
        },
    );
    assert_eq!(wood, runs);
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
fn minimap_cells_cover_rectangular_world_without_camera_offsets() {
    let size = [8192, 1024];
    assert_eq!(minimap_position(0, size), [16.0, 2.0]);
    assert_eq!(minimap_position(2570, size), [336.0, 42.0]);
    assert_eq!(minimap_position(65535, size), [8176.0, 1022.0]);
}

#[test]
fn only_an_attack_on_another_realm_within_reach_trades_blows() {
    use super::combat::{TRADING_BLOWS, trading_blows};
    // The bit sits above every possible unit kind field (kind + 1) << 4.
    assert!(f64::from(u32::from(u16::MAX) << 4) < TRADING_BLOWS);
    let at = [100.0, 100.0];
    // Hitting a foe next to it.
    assert!(trading_blows(true, 1, at, Some((2, [103.0, 104.0]))));
    // Marching on a foe far away is not a fight yet.
    assert!(!trading_blows(true, 1, at, Some((2, [140.0, 100.0]))));
    // Never a fight with one's own realm, whatever the order says.
    assert!(!trading_blows(true, 1, at, Some((1, [101.0, 100.0]))));
    // Not attacking, or no known target (an animal, a building out of view).
    assert!(!trading_blows(false, 1, at, Some((2, [101.0, 100.0]))));
    assert!(!trading_blows(true, 1, at, None));
}

#[test]
fn far_view_tags_distinguish_owned_roads_and_seats_sharing_a_colour() {
    use aoe_core::PlayerId;

    assert_eq!(road_tag(false), 23.0);
    assert_eq!(road_tag(true), 279.0);
    let rgb = [0x41, 0x91, 0xf5];
    assert_eq!(holding_key(PlayerId(0), rgb), 4_297_205.0);
    assert_eq!(
        holding_key(PlayerId(104), rgb),
        104.0 * 16_777_216.0 + 4_297_205.0
    );
}
