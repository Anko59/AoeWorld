use super::*;

#[test]
fn owner_review_collapse_uses_the_real_terminal_cell_in_its_single_direction_sheet() {
    assert_eq!(animation_layout(120, 1, 100), Some((100, 1)));
    assert_eq!(animation_layout(11, 32, 352), Some((11, 32)));
    assert!(animation_layout(120, 2, 100).is_none());
    assert!(animation_layout(120, 1, 0).is_none());
}
