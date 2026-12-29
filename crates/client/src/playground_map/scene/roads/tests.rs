use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn a_diagonal_reaches_both_shoulders_across_a_chunk_corner() {
    for dy in [-1, 1] {
        let m = joins(&HashSet::from([(31, 31), (32, 31 + dy)]));
        assert_eq!(m[&(31, 31)], 1 | corner(1, dy));
        assert_eq!(m[&(32, 31 + dy)], 1 | corner(-1, -dy));
        assert_eq!(m[&(32, 31)], corner(-1, dy));
        assert_eq!(m[&(31, 31 + dy)], corner(1, -dy));
    }
}

#[wasm_bindgen_test]
fn no_shortcuts_across_a_bend_or_crossing() {
    let m = joins(&HashSet::from([(0, 0), (1, 0), (0, 1)]));
    assert_eq!(m.len(), 3);
    assert_eq!(m[&(0, 0)], 1 | 2 | 8);
    let cross = joins(&HashSet::from([(0, 0), (1, 0), (0, 1), (-1, 0), (0, -1)]));
    assert_eq!(cross.len(), 5);
    assert_eq!(cross[&(0, 0)], 31);
    assert_eq!(joins(&HashSet::from([(4, 5)]))[&(4, 5)], 1);
}
