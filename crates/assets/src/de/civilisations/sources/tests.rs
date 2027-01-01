use super::*;

#[test]
fn owner_review_collapse_uses_the_real_terminal_cell_in_its_single_direction_sheet() {
    assert_eq!(animation_layout(120, 1, 100), Some((100, 1)));
    assert_eq!(animation_layout(11, 32, 352), Some((11, 32)));
    assert!(animation_layout(120, 2, 100).is_none());
    assert!(animation_layout(120, 1, 0).is_none());
}

#[test]
fn chemistry_pairs_each_flame_with_the_matching_shaft_pitch() {
    let mut shaft = Animation {
        file: String::new(),
        sprite: 0,
        frames: 7,
        angles: 8,
        seconds: 0.0,
        replay_delay: 0.0,
    };
    align_pitch(&mut shaft, 3, 8, 0.125);
    assert_eq!(shaft.seconds, 0.0);
    align_pitch(&mut shaft, 7, 8, 0.125);
    assert_eq!(shaft.seconds, 0.125);
    align_pitch(&mut shaft, 7, 8, 0.25);
    assert_eq!(shaft.seconds, 0.125);
}
