use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn owner_review_untimed_native_arrows_use_level_pitch() {
    let arrow = NativeAnimation {
        id: 3378,
        frames: 11,
        source_frames: 11,
        rows: 16,
        frame_seconds: 0.0,
        replay_seconds: 0.0,
        scale: 1,
    };
    assert_eq!(projectile_phase(arrow, 0.0), 5);
    assert_eq!(projectile_phase(arrow, 0.4), 5);
    assert_eq!(
        projectile_phase(
            NativeAnimation {
                frames: 1,
                source_frames: 1,
                ..arrow
            },
            0.4
        ),
        0
    );
    assert_eq!(
        projectile_phase(
            NativeAnimation {
                frame_seconds: 0.125,
                ..arrow
            },
            0.4
        ),
        3
    );
}

#[wasm_bindgen_test]
fn owner_review_stock_buildings_use_the_owner_architecture_and_age() {
    use aoe_assets::catalog::civilisations::BuildingArt;
    let row = |civ, id, clip| BuildingArt {
        civ,
        id,
        idle: Some(clip),
        open: None,
        construction: None,
        death: None,
        rubble: None,
        damaged: Vec::new(),
    };
    let catalogue = CivilisationArt {
        buildings: vec![
            row(1, 463, 10),
            row(1, 464, 11),
            row(12, 463, 20),
            row(12, 464, 21),
        ],
        ..Default::default()
    };
    for (civ, id, expected) in [(1, 463, 10), (1, 464, 11), (12, 463, 20), (12, 464, 21)] {
        let index = building_binding(&catalogue, Some(civ), None, Some(id)).unwrap();
        assert_eq!(catalogue.buildings[index].idle, Some(expected));
    }
    assert!(building_binding(&catalogue, Some(42), None, Some(463)).is_none());
}
