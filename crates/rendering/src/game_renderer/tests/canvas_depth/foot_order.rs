use super::*;
use crate::web::tests::occlusion::{BACK, BLOCKER, FRONT, foot_order_scene};

#[wasm_bindgen_test]
fn canvas_foot_order_keeps_each_body_behind_its_world_occluders() {
    let (atlas, sprites) = foot_order_scene();
    let layers = sprites.map(|sprite| {
        let frame = GameFrame {
            stream: 0,
            atlas: crate::AtlasAddress::new(0, sprite.uv),
            size: sprite.radius.map(|r| r * 128.0),
            anchor: [0.0; 2],
        };
        WorldLayer::Sprite(sprite, frame, f64::from(sprite.depths[0]), 0)
    });
    let (canvas, context) = target_canvas().expect("browser Canvas");
    let mut presentation = CanvasPresentation::new(128, 128);
    canvas_depth::render_canvas_world(
        &canvas,
        &context,
        &atlas,
        &mut presentation,
        &layers,
        test_camera(),
        false,
    )
    .unwrap();
    assert_eq!(pixel(&presentation.color_buffer, 64, 64), FRONT);
    assert_eq!(pixel(&presentation.color_buffer, 80, 64), BACK);
    assert_eq!(pixel(&presentation.color_buffer, 96, 64), BLOCKER);
}
