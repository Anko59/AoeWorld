use super::*;

/// A synthetic cursor: one opaque-ish pixel in the bottom left corner.
fn cursor(side: u8, hot: [u8; 2]) -> Vec<u8> {
    let side32 = u32::from(side);
    let pixels = side32 * side32 * 4;
    let mask = side32.div_ceil(32) * 4 * side32;
    let mut bytes = vec![0, 0, 2, 0, 1, 0, side, side, 0, 0, hot[0], 0, hot[1], 0];
    for value in [40 + pixels + mask, 22, 40, side32, side32 * 2] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend([1, 0, 32, 0]);
    bytes.resize(62 + (pixels + mask) as usize, 0);
    bytes[62..66].copy_from_slice(&[21, 34, 55, 144]);
    bytes
}

#[test]
fn both_sizes_keep_their_hot_spot_and_turn_bottom_up_bgra_into_rgba() {
    for (side, hot, length) in [(32, [15, 15], 4286), (48, [9, 43], 9662)] {
        let bytes = cursor(side, hot);
        assert_eq!(bytes.len(), length);
        let planes = decode(&bytes).unwrap();
        let side = usize::from(side);
        assert_eq!(
            (usize::from(planes.width), usize::from(planes.height)),
            (side, side)
        );
        assert_eq!(
            (planes.hotspot_x, planes.hotspot_y),
            (i32::from(hot[0]), i32::from(hot[1]))
        );
        let last_row = (side - 1) * side * 4;
        assert_eq!(&planes.color[last_row..last_row + 4], &[55, 34, 21, 144]);
    }
}

#[test]
fn truncated_resized_and_outlying_cursors_are_refused() {
    let bytes = cursor(32, [0, 0]);
    assert!(decode(&bytes[..4285]).is_err());
    assert!(decode(&bytes[..10]).is_err());
    assert!(decode(&cursor(32, [32, 0])).is_err());
    assert!(decode(&cursor(32, [0, 32])).is_err());
    assert!(decode(&cursor(64, [0, 0])).is_err());
    for at in [2, 7, 14, 18, 22, 26, 30, 36, 38] {
        let mut wrong = bytes.clone();
        wrong[at] ^= 1;
        assert!(decode(&wrong).is_err(), "byte {at}");
    }
}

#[test]
fn real_de_cursors_decode_in_both_sizes() {
    let Some(root) = std::env::var_os("AOE_DE_DIR") else {
        return;
    };
    let mut sources = BTreeMap::new();
    add_sources(&mut sources, Path::new(&root));
    assert_eq!(sources.len(), NAMES.len() * VARIANTS.len());
    for source in sources.values() {
        let planes = decode(&read_bounded(&source.path).unwrap())
            .unwrap_or_else(|error| panic!("{}: {error}", source.path.display()));
        assert!(
            planes
                .color
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] != 0),
            "{}",
            source.id
        );
    }
}
