//! GPU pixels: hidden contours, transparent coverage and normal visible bodies.
use super::terrain_blend::{assert_pixel, read_pixels, surface_renderer_with_atlas};
use super::*;

pub(crate) const FRONT: [u8; 4] = [30, 80, 220, 255];
pub(crate) const BACK: [u8; 4] = [220, 30, 80, 255];
pub(crate) const BLOCKER: [u8; 4] = [8, 160, 50, 255];

pub(crate) fn decal_scene() -> (Vec<u8>, [Sprite; 5]) {
    let mut atlas = vec![0; crate::GAME_ATLAS_BYTES];
    atlas[..12].copy_from_slice(&[200, 80, 40, 255, 0, 0, 0, 128, 30, 80, 220, 255]);
    let quad = |x: f32, center, width, depth| Sprite {
        position: [center, 0.0],
        radius: [width, 0.75],
        color: [1.0; 4],
        uv: [x / 2048.0, 0.0, 1.0 / 2048.0, 1.0 / 2048.0],
        depths: [depth; 4],
        terrain_blend: [[0.0; 4]; 2],
        pages: [0; 4],
    };
    let shadow = |center, depth| Sprite {
        pages: [0, 0, 0, Sprite::GROUND],
        ..quad(1.0, center, 0.5, depth)
    };
    (
        atlas,
        [
            quad(0.0, 0.0, 1.0, 10.0),
            shadow(-0.5, 0.0),
            shadow(0.5, 20.0),
            quad(2.0, 0.5, 0.25, 11.0).with_painter_order(64.0),
            Sprite {
                color: [1.0, 1.0, 1.0, 0.5],
                ..quad(0.0, 0.5, 0.1, 11.0).with_painter_order(70.0)
            },
        ],
    )
}

pub(crate) const DECAL_PROBES: [[u32; 2]; 4] = [[32, 64], [68, 64], [110, 64], [96, 64]];
pub(crate) const DECAL_COLORS: [[u8; 4]; 4] = [
    [100, 40, 20, 255],
    [100, 40, 20, 255],
    FRONT,
    [115, 80, 130, 255],
];

#[wasm_bindgen_test]
async fn webgpu_decals_blend_over_relief_and_keep_terrain_depth_for_units() {
    let (atlas, sprites) = decal_scene();
    let mut renderer = surface_renderer_with_atlas(&atlas).await;
    assert!(renderer.render_sprites(&sprites).unwrap().did_present);
    let pixels = read_pixels(&renderer, 5, DECAL_PROBES).await;
    for (actual, expected) in pixels.into_iter().zip(DECAL_COLORS) {
        assert_pixel(actual, expected);
    }
}

pub(crate) fn foot_order_scene() -> (Vec<u8>, [Sprite; 3]) {
    let mut atlas = vec![0; crate::GAME_ATLAS_BYTES];
    for (x, color) in [BLOCKER, BACK, FRONT].into_iter().enumerate() {
        atlas[x * 4..x * 4 + 4].copy_from_slice(&color);
    }
    let sprite = |x: f32, depth| Sprite {
        position: [0.0; 2],
        radius: [0.4; 2],
        color: [1.0; 4],
        uv: [x / 2048.0, 0.0, 1.0 / 2048.0, 1.0 / 2048.0],
        depths: [depth; 4],
        terrain_blend: [[0.0; 4]; 2],
        pages: [0; 4],
    };
    (
        atlas,
        [
            Sprite {
                position: [0.375, 0.0],
                radius: [0.1875, 0.4],
                ..sprite(0.0, 2.0)
            },
            sprite(1.0, 3.0).with_painter_order(60.0),
            sprite(2.0, 1.0).with_painter_order(70.0),
        ],
    )
}

#[wasm_bindgen_test]
async fn webgpu_foot_order_keeps_each_body_behind_its_world_occluders() {
    let (atlas, sprites) = foot_order_scene();
    let mut renderer = surface_renderer_with_atlas(&atlas).await;
    let counters = renderer.render_sprites(&sprites).unwrap();
    assert_eq!(counters.draw_calls, 2);
    let pixels = read_pixels(&renderer, 3, [[64, 64], [80, 64], [96, 64]]).await;
    assert_eq!(pixels, [FRONT, BACK, BLOCKER]);
    renderer.device.destroy();
}

#[wasm_bindgen_test]
async fn shutting_down_a_renderer_unconfigures_its_canvas() {
    let canvas = web_sys::window()
        .unwrap()
        .document()
        .unwrap()
        .create_element("canvas")
        .unwrap()
        .dyn_into::<web_sys::HtmlCanvasElement>()
        .unwrap();
    let renderer = Renderer::new(canvas.clone()).await.unwrap();
    let context = canvas.get_context("webgpu").unwrap().unwrap();
    let get_configuration = js_sys::Reflect::get(&context, &"getConfiguration".into())
        .unwrap()
        .dyn_into::<js_sys::Function>()
        .unwrap();
    assert!(get_configuration.call0(&context).unwrap().is_object());
    renderer.shutdown();
    assert!(get_configuration.call0(&context).unwrap().is_null());
}

#[wasm_bindgen_test]
async fn resource_hover_modes_follow_visible_sprite_alpha_and_preserve_the_interior() {
    let mut renderer = surface_renderer_with_atlas(&atlas()).await;
    for mode in [0, 16, 32] {
        let resource = Sprite {
            pages: [0, 0, 0, mode],
            ..unit([0.0; 4])
        };
        let counters = renderer.render_sprites(&[resource]).unwrap();
        assert_eq!(counters.draw_calls, if mode == 0 { 1 } else { 2 });
        let pixels = read_pixels(&renderer, 1, [[40, 64], [44, 64], [64, 64], [36, 64]]).await;
        assert_pixel(pixels[2], [220, 30, 80, 255]);
        assert_pixel(pixels[3], [0, 0, 0, 255]);
        if mode == 0 {
            assert_pixel(pixels[0], [220, 30, 80, 255]);
        } else {
            assert!(pixels[0][1] > 60, "warm rim must reach the body edge");
        }
        if mode == 32 {
            assert!(pixels[1][1] > 50, "glow has a softer, wider falloff");
        } else {
            assert_pixel(pixels[1], [220, 30, 80, 255]);
        }
    }
    renderer.device.destroy();
}

#[wasm_bindgen_test]
async fn resource_hover_never_bleeds_through_a_nearer_object_or_recolours_its_shadow() {
    let mut renderer = surface_renderer_with_atlas(&atlas()).await;
    for mode in [16, 32] {
        let resource = Sprite {
            pages: [0, 0, 0, mode],
            ..unit([0.0; 4])
        };
        renderer.render_sprites(&[resource, blocker(4)]).unwrap();
        let pixels = read_pixels(&renderer, 2, [[87, 64], [64, 64], [40, 64]]).await;
        assert_pixel(pixels[0], [240, 200, 20, 255]);
        assert_pixel(pixels[1], [240, 200, 20, 255]);
        assert!(pixels[2][1] > 60);
        let shadow = Sprite {
            color: [0.0, 0.0, 0.0, 0.2],
            ..resource
        };
        renderer.render_sprites(&[shadow]).unwrap();
        let pixels = read_pixels(&renderer, 1, [[40, 64]]).await;
        assert_pixel(pixels[0], [0, 0, 0, 255]);
    }
    renderer.device.destroy();
}

/// The hidden part's line: its owner's colour at 65 % over the occluder.
pub(crate) fn outlined(owner: [f32; 3]) -> [u8; 4] {
    let tree = [240.0, 200.0, 20.0];
    let [r, g, b] =
        std::array::from_fn(|c| (tree[c] * 0.35 + owner[c] * 255.0 * 0.65).round() as u8);
    [r, g, b, 255]
}

fn atlas() -> Vec<u8> {
    let mut pixels = vec![0; crate::GAME_ATLAS_BYTES];
    for y in 0..16 {
        for x in 0..16 {
            let at = (y * 2048 + x) * 4;
            if (2..14).contains(&x) && (2..14).contains(&y) {
                pixels[at..at + 4].copy_from_slice(&[220, 30, 80, 255]);
            }
            let at = (y * 2048 + x + 32) * 4;
            if !(2..4).contains(&x) || !(7..9).contains(&y) {
                pixels[at..at + 4].copy_from_slice(&[240, 200, 20, 255]);
            }
        }
    }
    pixels
}

#[wasm_bindgen_test]
async fn a_hovered_low_object_does_not_gain_tall_object_occlusion() {
    let mut renderer = surface_renderer_with_atlas(&atlas()).await;
    renderer
        .render_sprites(&[unit([0.0, 0.0, 1.0, 1.0]), blocker(16)])
        .unwrap();
    let pixels = read_pixels(&renderer, 2, [[87, 64], [40, 64]]).await;
    assert_pixel(pixels[0], [240, 200, 20, 255]);
    assert_pixel(pixels[1], [220, 30, 80, 255]);
    renderer.device.destroy();
}

fn unit(color: [f32; 4]) -> Sprite {
    Sprite {
        position: [0.0; 2],
        radius: [0.5; 2],
        color: [1.0; 4],
        uv: [0.0, 0.0, 16.0 / 2048.0, 16.0 / 2048.0],
        terrain_blend: [color, [0.0; 4]],
        pages: [0, 0, 0, 8],
        depths: [0.0; 4],
    }
}

fn blocker(kind: u32) -> Sprite {
    Sprite {
        position: [0.5, 0.0],
        radius: [0.5, 0.75],
        uv: [32.0 / 2048.0, 0.0, 16.0 / 2048.0, 16.0 / 2048.0],
        pages: [0, 0, 0, kind],
        depths: [1.0; 4],
        ..unit([0.0; 4])
    }
}

#[wasm_bindgen_test]
async fn hidden_unit_contours_use_each_player_colour_and_visible_parts_stay_native() {
    let mut renderer = surface_renderer_with_atlas(&atlas()).await;
    for color in [[0.0, 0.0, 1.0, 1.0], [0.0, 1.0, 0.0, 1.0]] {
        let actor = unit(color);
        for mirrored in [false, true] {
            let mut actor = actor;
            if mirrored {
                actor.uv[0] += actor.uv[2];
                actor.uv[2] = -actor.uv[2];
            }
            for reversed in [false, true] {
                let objects = if reversed {
                    [blocker(4), actor]
                } else {
                    [actor, blocker(4)]
                };
                renderer.render_sprites(&objects).unwrap();
                let pixels = read_pixels(
                    &renderer,
                    2,
                    [[87, 64], [48, 64], [72, 64], [80, 64], [95, 64]],
                )
                .await;
                assert_pixel(pixels[0], outlined([color[0], color[1], color[2]]));
                assert_pixel(pixels[1], [220, 30, 80, 255]);
                assert_pixel(pixels[2], [220, 30, 80, 255]); // Transparent window.
                assert_pixel(pixels[3], [240, 200, 20, 255]); // No fill inside.
                assert_pixel(pixels[4], [240, 200, 20, 255]); // Outside actor alpha.
            }
        }
    }
    renderer.device.destroy();
}

#[wasm_bindgen_test]
async fn contours_require_a_tall_occluder_and_a_unit_behind_it() {
    let mut renderer = surface_renderer_with_atlas(&atlas()).await;
    for kind in [0, 1, 8] {
        // Ordinary objects, terrain quads, other units.
        renderer
            .render_sprites(&[unit([0.0, 0.0, 1.0, 1.0]), blocker(kind)])
            .unwrap();
        assert_pixel(
            read_pixels(&renderer, 2, [[87, 64]]).await[0],
            [240, 200, 20, 255],
        );
    }
    let mut actor = unit([0.0, 0.0, 1.0, 1.0]);
    actor.depths = [2.0; 4];
    renderer.render_sprites(&[blocker(4), actor]).unwrap();
    assert_pixel(
        read_pixels(&renderer, 2, [[87, 64]]).await[0],
        [220, 30, 80, 255],
    );
    renderer.device.destroy();
}

#[wasm_bindgen_test]
async fn equal_depth_contours_follow_the_final_painter_and_never_replace_visible_parts() {
    let mut renderer = surface_renderer_with_atlas(&atlas()).await;
    let mut actor = unit([0.0, 0.0, 1.0, 1.0]);
    actor.depths = [1.0; 4];
    for (sprites, expected) in [
        ([actor, blocker(4)], outlined([0.0, 0.0, 1.0])),
        ([blocker(4), actor], [220, 30, 80, 255]),
    ] {
        renderer.render_sprites(&sprites).unwrap();
        assert_pixel(read_pixels(&renderer, 2, [[87, 64]]).await[0], expected);
    }
    renderer.device.destroy();
}

#[wasm_bindgen_test]
async fn translucent_shadows_do_not_turn_visible_unit_pixels_into_contours() {
    let mut pixels = atlas();
    for y in 0..16 {
        for x in 32..48 {
            let alpha = &mut pixels[(y * 2048 + x) * 4 + 3];
            if *alpha > 0 {
                *alpha = 128;
            }
        }
    }
    let mut renderer = surface_renderer_with_atlas(&pixels).await;
    renderer
        .render_sprites(&[unit([0.0, 0.0, 1.0, 1.0]), blocker(4)])
        .unwrap();
    assert_pixel(
        read_pixels(&renderer, 2, [[87, 64]]).await[0],
        [230, 115, 50, 255],
    );
    renderer.device.destroy();
}

#[wasm_bindgen_test]
async fn contours_survive_resize_with_one_extra_draw_and_the_same_instance_buffer() {
    let mut renderer = surface_renderer_with_atlas(&atlas()).await;
    let scene = [unit([0.0, 0.0, 1.0, 1.0]), blocker(4)];
    let first = renderer.render_sprites(&scene).unwrap();
    renderer.resize(256, 128);
    let resized = renderer.render_sprites(&scene).unwrap();
    assert_pixel(
        read_pixels(&renderer, 2, [[175, 64]]).await[0],
        outlined([0.0, 0.0, 1.0]),
    );
    assert_eq!(resized.draw_calls, 2);
    assert_eq!(resized.gpu_buffer_bytes, first.gpu_buffer_bytes);
    assert_eq!(
        resized.persistent_gpu_resources,
        first.persistent_gpu_resources
    );
    renderer.device.destroy();
}

#[wasm_bindgen_test]
async fn contours_survive_instance_buffer_growth_and_shrinking_scenes() {
    let mut renderer = surface_renderer_with_atlas(&atlas()).await;
    let scene = [unit([0.0, 0.0, 1.0, 1.0]), blocker(4)];
    let first = renderer.render_sprites(&scene).unwrap();
    // A crowded late-game frame outgrows the buffer; the next frames shrink back.
    let filler = Sprite {
        position: [4.0, 4.0],
        radius: [0.01; 2],
        depths: [0.5; 4],
        ..unit([0.0; 4])
    };
    let mut crowd = vec![filler; instance_buffer::INITIAL_CAPACITY + 64];
    crowd.extend(scene);
    for frame in [&crowd[..], &scene[..], &crowd[..], &scene[..]] {
        let counters = renderer.render_sprites(frame).unwrap();
        assert!(counters.did_present);
        assert_pixel(
            read_pixels(&renderer, frame.len() as u32, [[87, 64]]).await[0],
            outlined([0.0, 0.0, 1.0]),
        );
    }
    assert!(renderer.render_sprites(&scene).unwrap().gpu_buffer_bytes >= first.gpu_buffer_bytes);
    renderer.device.destroy();
}

#[wasm_bindgen_test]
async fn a_unit_that_is_mostly_in_view_gets_no_outline() {
    let mut renderer = surface_renderer_with_atlas(&atlas()).await;
    // The blocker hides only the right edge of the body.
    let edge = Sprite {
        position: [0.75, 0.0],
        ..blocker(4)
    };
    renderer
        .render_sprites(&[unit([0.0, 0.0, 1.0, 1.0]), edge])
        .unwrap();
    assert_pixel(
        read_pixels(&renderer, 2, [[87, 64]]).await[0],
        [240, 200, 20, 255],
    );
    renderer.device.destroy();
}
