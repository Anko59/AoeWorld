use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn only_orders_that_name_a_place_wait_for_a_click() {
    for code in [4, 5, 7, 8, 11, 12, 20, 30, 33, 40] {
        assert!(needs_place(code), "order {code} names a place");
    }
    for code in [0, 1, 2, 3, 6, 9, 10, 13, 14, 21, 41] {
        assert!(!needs_place(code), "order {code} takes effect where given");
    }
}
