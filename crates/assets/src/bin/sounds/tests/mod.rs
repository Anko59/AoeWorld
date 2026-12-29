use super::*;

fn wave() -> Vec<u8> {
    let mut data = b"RIFF\x26\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    data.extend(8000u32.to_le_bytes());
    data.extend(16000u32.to_le_bytes());
    data.extend(b"\x02\0\x10\0data\x02\0\0\0\0\0");
    data
}

#[test]
fn rejects_truncation_wrong_format_and_long_effects() {
    let mut data = wave();
    validate(&data).unwrap();
    for n in 0..data.len() {
        assert!(validate(&data[..n]).is_err());
    }
    for i in [0, 4, 8, 16, 20, 22, 24, 28, 32, 34, 36, 40] {
        data[i] ^= 1;
        assert!(validate(&data).is_err());
        data[i] ^= 1;
    }
    data.resize(64046, 0);
    data[4..8].copy_from_slice(&64038u32.to_le_bytes());
    data[40..44].copy_from_slice(&64002u32.to_le_bytes());
    assert!(validate(&data).is_err());
}

#[test]
fn publishes_variants_together_and_preserves_art_on_error() {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let path = dst.path().join("interface.json");
    fs::write(&path, r#"{"art":true}"#).unwrap();
    fs::write(src.path().join("select.1.wav"), wave()).unwrap();
    fs::write(src.path().join("select.2.wav"), wave()).unwrap();
    fs::write(src.path().join("order.wav"), wave()).unwrap();
    attach(dst.path(), &own(src.path(), dst.path()).unwrap()).unwrap();
    let before = fs::read(&path).unwrap();
    let data: Value = serde_json::from_slice(&before).unwrap();
    assert_eq!(data["art"], true);
    let list = fs::read(dst.path().join(data["sounds"].as_str().unwrap())).unwrap();
    let list: Value = serde_json::from_slice(&list).unwrap();
    let select = list["cues"]["select"].as_u64().unwrap() as usize;
    assert_eq!(list["sets"][select].as_array().unwrap().len(), 2);
    for clip in list["clips"].as_array().unwrap() {
        assert!(dst.path().join(clip[0].as_str().unwrap()).is_file());
        assert_eq!(clip[1], 1.0);
    }
    fs::write(src.path().join("order.wav"), []).unwrap();
    assert!(own(src.path(), dst.path()).is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
    let empty = tempfile::tempdir().unwrap();
    attach(dst.path(), &own(empty.path(), dst.path()).unwrap()).unwrap();
    let data: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(
        data,
        serde_json::json!({"art": true}),
        "sounds are off again"
    );
}
