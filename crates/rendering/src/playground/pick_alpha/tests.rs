use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

fn frame() -> GameFrame {
    GameFrame {
        stream: 0,
        atlas: super::super::AtlasAddress {
            page: 2,
            uv: [0.5, 0.0, 4.0 / 2048.0, 2.0 / 2048.0],
        },
        size: [4.0, 2.0],
        anchor: [0.0; 2],
    }
}

fn tile(alpha: [[u8; 4]; 2]) -> Vec<u8> {
    let mut tile = vec![0_u8; 4 * 2 * 4];
    for (row, cols) in alpha.iter().enumerate() {
        for (col, a) in cols.iter().enumerate() {
            tile[(row * 4 + col) * 4 + 3] = *a;
        }
    }
    tile
}

#[wasm_bindgen_test]
fn mask_bits_follow_alpha_threshold_and_mirroring() {
    let mut masks = PickMasks::default();
    masks.note_tile(
        [2, 1024, 0, 4, 2],
        &tile([[0, 255, 0x40, 0x41], [255, 0, 128, 0]]),
        4,
        [0, 0],
    );
    let mut art_masks = PickMasks::default();
    std::mem::swap(&mut masks, &mut art_masks);
    let hit = |fx: f64, fy: f64, mirrored: bool, masks: &PickMasks| {
        // Sample through the same rectangle maths the picking entry uses.
        let rect = atlas_rect(&frame()).unwrap();
        let (mut u, mut du) = (frame().atlas.uv[0], frame().atlas.uv[2]);
        if mirrored {
            u += du;
            du = -du;
        }
        let side = f64::from(GAME_ATLAS_SIDE);
        let col = ((f64::from(u) + fx * f64::from(du)) * side).floor() as u32 - rect[1];
        let row = ((fy * 2.0).floor()) as u32;
        masks.opaque(rect, col.min(3), row.min(1)).unwrap_or(true)
    };
    assert!(hit(0.3, 0.25, false, &art_masks));
    assert!(!hit(0.1, 0.25, false, &art_masks), "transparent texel");
    assert!(
        !hit(0.6, 0.25, false, &art_masks),
        "alpha == threshold misses"
    );
    assert!(hit(0.9, 0.25, false, &art_masks));
    assert!(hit(0.1, 0.75, false, &art_masks));
    assert!(!hit(0.4, 0.75, false, &art_masks));
    // Mirrored drawing flips the sampled column.
    assert!(!hit(0.9, 0.25, true, &art_masks));
    assert!(hit(0.1, 0.25, true, &art_masks));
    assert_eq!(art_masks.bytes(), 1, "8 texels pack into one byte");
}

#[wasm_bindgen_test]
fn frames_without_masks_keep_rectangle_behaviour() {
    let masks = PickMasks::default();
    let rect = atlas_rect(&frame()).unwrap();
    assert_eq!(masks.opaque(rect, 0, 0), None);
    assert_eq!(
        atlas_rect(&GameFrame {
            atlas: super::super::AtlasAddress {
                page: 0,
                uv: [0.0; 4]
            },
            ..frame()
        }),
        None
    );
}
