//! Real WebGL2 minification pixels: the same fixture and expectations as the
//! Canvas kernel, within the one-channel tolerance of the WebGL tests.
use super::fixture;
use super::*;
use crate::game_renderer::webgl_tests::{
    readback::{check_pixel, snapshot},
    target,
};

#[wasm_bindgen_test]
fn webgl_draws_minified_and_native_pixels_without_atlas_leaks() {
    let checker = fixture::placed(
        fixture::CHECKER,
        [32.0, 32.0],
        [4.0; 2],
        false,
        fixture::PHASE,
    );
    let halo = fixture::placed(
        fixture::HALO,
        [40.0, 32.0],
        [8.0; 2],
        false,
        fixture::HALO_PHASE,
    );
    let native = fixture::placed(
        fixture::CHECKER,
        [64.0, 32.0],
        [16.0; 2],
        false,
        fixture::PHASE,
    );
    let (canvas, mut renderer) = target(&fixture::atlas());
    let mut sprites = [checker.sprite, halo.sprite, native.sprite];
    assert_eq!(std::mem::size_of::<Sprite>(), 112, "shared GPU sprite ABI");
    assert!(
        renderer.render(&mut sprites).expect("actual WebGL2 render"),
        "frame not presented"
    );

    let image = snapshot(&canvas);
    let assert_pixel = |x, y, expected| check_pixel(image(x, y), x, y, expected);
    let expected = fixture::box_average([
        fixture::checker([0, 0]),
        fixture::checker([0, 2]),
        fixture::checker([2, 0]),
        fixture::checker([2, 2]),
    ])
    .unwrap();
    assert_eq!(expected, [0, 128, 0, 255]);
    let [left, top] = checker.left_top.map(|value| value as u32);
    for y in top..top + 4 {
        for x in left..left + 4 {
            assert_pixel(x, y, expected);
        }
    }
    // Confinement: no red from the adjacent atlas entry, and the pixel past
    // the quad edge stays background.
    for [x, y] in [[left + 4, top], [left + 4, top + 4], [left - 1, top + 4]] {
        assert_pixel(x, y, fixture::BACKGROUND);
    }

    let [left, top] = halo.left_top.map(|value| value as u32);
    // Column tap pairs (frame-local x): {0,0} clamped, {1,2}, {3,4}, {5,6}
    // opaque green, {7,8} mixed, {9,10}, {11,12}, {13,14} fully transparent.
    let mixed = fixture::box_average([
        fixture::halo(7),
        fixture::halo(7),
        fixture::halo(8),
        fixture::halo(8),
    ])
    .unwrap();
    for row in 0..8 {
        for column in 0..8 {
            let expected = match column {
                0..=3 => fixture::GREEN,
                4 => fixture::over(mixed, fixture::BACKGROUND),
                _ => fixture::BACKGROUND,
            };
            assert_pixel(left + column, top + row, expected);
        }
    }
    for row in 0..8 {
        assert_pixel(left + 8, top + row, fixture::BACKGROUND);
    }

    let [left, top] = native.left_top.map(|value| value as u32);
    for y in 0..16_u32 {
        for x in 0..16_u32 {
            assert_pixel(left + x, top + y, fixture::checker([x, y]));
        }
    }
    assert_pixel(left + 16, top, fixture::BACKGROUND);
}

#[wasm_bindgen_test]
async fn webgl_terrain_quads_keep_dev_pixels_at_quarter_and_native_zoom_with_objects() {
    for zoom in [0.25, 1.0] {
        let (_, quads, atlas) = terrain_pixels::scene(zoom);
        let expected = terrain_pixels::nearest_image(&quads, &atlas, true);
        let (canvas, mut renderer) = target(&atlas);
        for objects in [false, true] {
            let mut packets: Vec<_> = quads.iter().map(|q| q.0).collect();
            if objects {
                packets.push(
                    fixture::placed(fixture::CHECKER, [4.0; 2], [4.0; 2], false, fixture::PHASE)
                        .sprite,
                );
            }
            assert!(renderer.render(&mut packets).unwrap());
            let image = snapshot(&canvas);
            for [x, y] in terrain_pixels::PROBES {
                assert_eq!(
                    image(x, y),
                    fixture::pixel(&expected, x, y),
                    "terrain zoom{zoom} objects{objects} pixel{x},{y}"
                );
            }
            if objects {
                check_pixel(image(5, 5), 5, 5, [0, 128, 0, 255]);
            } else {
                // The next render grows instance storage. Let the browser expose
                // fence completion even though the pixel readback is synchronous.
                for _ in 0..100 {
                    super::super::webgl_tests::browser_turn().await;
                    renderer.check_health().unwrap();
                    if renderer.atlas_updates_ready() {
                        break;
                    }
                }
                assert!(
                    renderer.atlas_updates_ready(),
                    "terrain draw did not retire"
                );
            }
        }
    }
}
