use super::RING_POINTS;

#[wasm_bindgen_test::wasm_bindgen_test]
fn fixed_ring_points_match_original_trigonometry_bits() {
    for (index, [cos, sin]) in RING_POINTS.into_iter().enumerate() {
        let angle = index as f32 * std::f32::consts::TAU / 48.0;
        assert_eq!(cos.to_bits(), angle.cos().to_bits());
        assert_eq!(sin.to_bits(), angle.sin().to_bits());
    }
}
