use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn only_orders_that_name_a_place_wait_for_a_click() {
    for code in [4, 5, 7, 8, 11, 12] {
        assert!(needs_place(code), "order {code} names a place");
    }
    for code in [0, 1, 2, 3, 6, 9, 10, 13, 14] {
        assert!(!needs_place(code), "order {code} takes effect where given");
    }
}

#[wasm_bindgen_test]
fn a_retreat_aims_beside_the_castle_never_at_its_own_tiles() {
    let castle = TileRect::from_xywh(10, 10, 4, 4);
    // The first open tile is below the Castle, outside its own tiles.
    assert_eq!(beside(castle, |_| true), Some(TileCoord::new(9, 14)));
    // A wall of blocked ground around it pushes the march one ring out.
    let ring = TileRect::from_xywh(9, 9, 6, 6);
    let farther = beside(castle, |t| !ring.contains(t));
    assert!(farther.is_some_and(|t| !ring.contains(t)));
    assert_eq!(beside(castle, |_| false), None);
}
