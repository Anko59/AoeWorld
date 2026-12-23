use super::{JUMP, glide};
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn the_camera_glides_to_a_near_army_and_jumps_to_a_far_one() {
    assert_eq!(
        glide([0.0, 0.0], [JUMP + 1.0, 3.0], 16.0),
        [JUMP + 1.0, 3.0]
    );
    let mut at = [0.0, 0.0];
    for _ in 0..240 {
        let next = glide(at, [60.0, -30.0], 16.0);
        assert!(next[0] >= at[0] && next[0] <= 60.0);
        at = next;
    }
    assert!((at[0] - 60.0).abs() < 0.1 && (at[1] + 30.0).abs() < 0.1);
}
