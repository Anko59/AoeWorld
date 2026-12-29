use super::*;

#[cfg(target_os = "linux")]
#[test]
fn safe_mapping_survives_truncation_of_an_unsealed_source() {
    use std::io::Write;
    let mut source = tempfile::tempfile().unwrap();
    source.write_all(b"immutable navigation").unwrap();
    let mapping = immutable::map(&mut source, 20, &|| false).unwrap();
    source.set_len(0).unwrap();
    assert_eq!(&mapping[..], b"immutable navigation");
}
