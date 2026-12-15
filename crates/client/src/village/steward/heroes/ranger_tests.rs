use super::*;
use aoe_core::TileCoord;
use wasm_bindgen_test::wasm_bindgen_test;

fn card(crew: u8) -> RangerStatus {
    RangerStatus {
        crew,
        sighted: 2,
        last_sighting: Some(TileCoord::new(30, 31)),
        held_by_king: true,
        intent: Some(RangerIntent::Watch(TileCoord::new(40, 50))),
    }
}

#[wasm_bindgen_test]
fn the_card_names_the_crew_the_sightings_and_the_intent() {
    let text = describe(card(6));
    assert!(text.contains("Scouts 6/8"));
    assert!(text.contains("2 in sight, nearest at 30, 31"));
    assert!(text.contains("watching 40, 50"));
    assert!(text.contains("held by the King"));
}

#[wasm_bindgen_test]
fn a_ranger_on_its_own_judgement_remembers_its_last_sighting() {
    let mut free = card(0);
    free.held_by_king = false;
    free.intent = None;
    free.sighted = 0;
    let text = describe(free);
    assert!(text.contains("own judgement"));
    assert!(text.contains("none in sight, last at 30, 31"));
    assert!(!text.contains("held by the King"));
    free.last_sighting = None;
    assert!(describe(free).contains("no enemy seen"));
}
