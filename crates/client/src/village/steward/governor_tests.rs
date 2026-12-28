use super::*;
use aoe_core::TileCoord;
use wasm_bindgen_test::wasm_bindgen_test;

fn report(stewards: u8) -> GovernorReport {
    GovernorReport {
        province: 7,
        stewards,
        vassals: 1,
        held_by_king: true,
        intent: Some(GovernorIntent::FoundTown(TileCoord::new(40, 50))),
        capacity: 6,
        towns: [None; aoe_protocol::GOVERNOR_TOWNS],
        castle: None,
        income: [0; 4],
        stops: Default::default(),
    }
}

#[wasm_bindgen_test]
fn the_card_names_the_province_staffing_and_intent() {
    let text = describe(report(4));
    assert!(text.contains("Province 7"));
    assert!(text.contains("Stewards 4/6"));
    assert!(text.contains("Vassals 1"));
    assert!(text.contains("founding a town near 40, 50"));
    assert!(text.contains("held by the King"));
}

#[wasm_bindgen_test]
fn staffing_above_the_design_capacity_is_shown_not_clipped() {
    assert!(describe(report(9)).contains("Stewards 9/6"));
    let mut free = report(0);
    free.capacity = 12;
    free.vassals = 5;
    assert!(describe(free).contains("Stewards 0/12 · Vassals 5"));
    free.held_by_king = false;
    free.intent = None;
    let text = describe(free);
    assert!(text.contains("own judgement"));
    assert!(!text.contains("held by the King"));
}
