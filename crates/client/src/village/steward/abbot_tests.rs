use super::*;
use aoe_core::TileCoord;
use wasm_bindgen_test::wasm_bindgen_test;

fn card(crew: u8) -> AbbotStatus {
    AbbotStatus {
        crew,
        carrying: 2,
        held_by_king: true,
        intent: Some(AbbotIntent::AttachTown(TileCoord::new(40, 50))),
    }
}

#[wasm_bindgen_test]
fn the_card_names_the_crew_relics_and_intent() {
    let text = describe(card(7));
    assert!(text.contains("Monks 7/10"));
    assert!(text.contains("carrying 2"));
    assert!(text.contains("serving the town at 40, 50"));
    assert!(text.contains("held by the King"));
}

#[wasm_bindgen_test]
fn an_abbot_on_its_own_judgement_says_so() {
    let mut free = card(0);
    free.held_by_king = false;
    free.intent = None;
    free.carrying = 0;
    let text = describe(free);
    assert!(text.contains("own judgement"));
    assert!(!text.contains("held by the King"));
}

#[wasm_bindgen_test]
fn a_general_is_named_by_its_id() {
    let mut healing = card(3);
    healing.intent = Some(AbbotIntent::AttachGeneral(EntityId(12)));
    assert!(describe(healing).contains("healing with General 12"));
}
