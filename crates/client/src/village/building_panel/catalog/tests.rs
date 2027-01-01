use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn bundled_siphons_menu_has_name_and_portrait() {
    assert!(building_ui::content::native_roster().is_none());
    let card = research(0, &[])
        .iter()
        .map(|value| Array::from(&value))
        .find(|row| row.get(7).as_string().as_deref() == Some("Siphons"))
        .expect("bundled Siphons card");
    assert_eq!(card.get(8).as_f64(), Some(909.0));
}
