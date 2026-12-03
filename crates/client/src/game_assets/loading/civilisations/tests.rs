use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn owner_review_imported_geometry_matches_stock_one_x_frames() {
    let stock = GameFrame {
        atlas: aoe_rendering::AtlasAddress {
            page: 0,
            uv: [0.0, 0.0, 1.0, 1.0],
        },
        stream: 27,
        size: [60.0, 92.0],
        anchor: [21.0, 76.0],
    };
    for (frame, resolution) in [
        (stock, 1),
        (
            GameFrame {
                size: [120.0, 184.0],
                anchor: [42.0, 152.0],
                ..stock
            },
            2,
        ),
    ] {
        let actual = geometry(frame, resolution);
        assert_eq!(actual.size, stock.size);
        assert_eq!(actual.anchor, stock.anchor);
        assert_eq!(actual.stream, stock.stream);
    }
}
