use super::loop_offset;

#[test]
fn neighbouring_ids_start_apart_in_eight_stable_steps() {
    let steps: Vec<f64> = (0..64).map(|id| loop_offset(id, 8.0)).collect();
    assert!(steps.windows(2).all(|pair| pair[0] != pair[1]));
    assert!(
        steps
            .iter()
            .all(|s| s.fract() == 0.0 && (0.0..8.0).contains(s))
    );
    for step in 0..8 {
        assert!(steps.contains(&f64::from(step)));
    }
    assert_eq!(loop_offset(17, 3.0), loop_offset(17, 3.0));
}
