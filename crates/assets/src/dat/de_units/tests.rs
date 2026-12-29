use super::*;
#[test]
fn unit_animation_fields_reject_truncated_or_unbounded_headers() {
    for n in 0..180 {
        assert!(parse(&vec![0; n], 0, 83).is_err());
    }
    assert!(find(b"wrong", &[83]).is_err());
    assert!(find(b"VER 8.9\0", &vec![83; 257]).is_err());
}
