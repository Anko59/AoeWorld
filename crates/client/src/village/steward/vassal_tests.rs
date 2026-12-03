use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn vassal_squad_rows_show_each_live_activity_and_omit_empty_squads() {
    let squads = [[2, 1, 5], [0; 3], [12, 0, 0], [0; 3], [0; 3]];
    assert_eq!(
        squads_text(squads),
        "Infantry · 5 attacking, 1 moving, 2 holding\nCavalry · 12 holding\n"
    );
    assert!(squads_text([[0; 3]; 5]).is_empty());
}

#[wasm_bindgen_test]
fn vassal_effects_show_live_plan_and_staffing_counts() {
    let mut effects = aoe_protocol::VassalEffects {
        fortifications: [[6, 3], [40, 22], [5, 2]],
        ring_radius: 70,
        road_tiles_left: 40,
        surveying_roads: false,
        builders: 8,
        builder_limit: 10,
        foundation_limit: 24,
    };
    let text = effects_text(effects);
    assert!(text.contains("6 towers planned, 3 built · 22/40 wall tiles · 2/5 gates"));
    assert!(text.contains("40 road tiles left"));
    assert!(text.contains("8 builders · cap 10 · 24 new foundations"));
    effects.surveying_roads = true;
    assert!(effects_text(effects).contains("Surveying road routes"));
}
