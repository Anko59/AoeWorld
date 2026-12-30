use super::number;

#[test]
fn native_speed_and_half_cent_decay_are_exact_and_bad_fields_fail() {
    assert_eq!(number(0.737, 1000.0).unwrap(), 737);
    assert_eq!(number(0.125, 1000.0).unwrap(), 125);
    for value in [f32::INFINITY, f32::NAN, -1.0, 0.1255, 66.0] {
        assert!(number(value, 1000.0).is_err());
    }
}
