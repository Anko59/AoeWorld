use super::*;
use aoe_core::ScreenPoint;
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

#[path = "web/tests/atlas_pages.rs"]
mod atlas_pages;
#[path = "web/tests/draw_ranges.rs"]
mod draw_range_tests;
#[path = "web/tests/frame_budget.rs"]
mod frame_budget;
#[path = "web/tests/grid.rs"]
mod grid;
#[path = "web/tests/instance_upload/mod.rs"]
mod instance_upload;
#[path = "web/tests/occlusion.rs"]
pub(crate) mod occlusion;
#[path = "web/tests/shader_cost.rs"]
mod shader_cost;
#[path = "web/tests/species.rs"]
mod species;
#[path = "web/tests/terrain_blend.rs"]
pub(crate) mod terrain_blend;
#[path = "web/tests/terrain_filter.rs"]
mod terrain_filter;
#[path = "web/tests/terrain_tiling.rs"]
mod terrain_tiling;

wasm_bindgen_test_configure!(run_in_browser);

#[wasm_bindgen_test]
async fn instance_buffer_grows_at_capacity_boundaries_with_layer_pressure() {
    let Some(window) = web_sys::window() else {
        assert!(false, "browser window is unavailable");
        return;
    };
    let Some(document) = window.document() else {
        assert!(false, "browser document is unavailable");
        return;
    };
    let Ok(element) = document.create_element("canvas") else {
        assert!(false, "canvas element cannot be created");
        return;
    };
    let Ok(canvas) = element.dyn_into::<web_sys::HtmlCanvasElement>() else {
        assert!(false, "canvas element has the wrong type");
        return;
    };
    canvas.set_width(64);
    canvas.set_height(64);
    let Ok(mut renderer) = Renderer::new(canvas).await else {
        assert!(false, "software WebGPU renderer is unavailable");
        return;
    };
    let camera = crate::SceneCamera {
        center: [0.5, 0.5],
        zoom: 1.0,
        viewport: [64.0, 64.0],
        focus_elevation_meters: 0.0,
    };
    let surfaces = vec![capacity_surface(); crate::surface_mesh::MAX_SURFACE_TRIANGLES];
    let objects = vec![solid_sprite(); CAPACITY];
    let ring = crate::game_grid::selection_ring(camera, [0.5, 0.5], 0.0)
        .into_iter()
        .map(|(sprite, _)| sprite)
        .collect::<Vec<_>>();
    let border = [(0.0, 16.0), (32.0, 32.0)].map(|(x, y)| aoe_core::ScreenPoint { x, y });
    let border = crate::game_grid::GridLine {
        ends: border,
        depths: [0.0; 2],
    };
    let grid = crate::game_grid::grid_sprites(&[border], camera.viewport, 0.0);
    assert_eq!(ring.len(), crate::game_grid::SELECTION_RING_SPRITES);
    assert!(!grid.is_empty());
    let mut sprites = objects;
    sprites.extend(ring);
    sprites.extend(grid);
    let Ok(supported) = instance_buffer::required_capacity(&surfaces, &sprites) else {
        assert!(
            false,
            "supported object, grid, and ring lists exceed the instance bound"
        );
        return;
    };
    assert!(supported > instance_buffer::INITIAL_CAPACITY);
    sprites.resize(supported + 1, solid_sprite());

    for (offset, expected_capacity) in [
        (supported - 1, supported - 1),
        (supported, supported),
        (supported + 1, supported + 1),
    ] {
        // Give WebDriver a browser turn between the three maximum-pressure
        // frames. The runner's output scrape has its own thirty-second script
        // deadline, independent of its three-hundred-second suite deadline.
        browser_turn().await;
        let sprite_count = offset - surfaces.len();
        let Ok(required) = instance_buffer::required_instance_count(surfaces.len(), sprite_count)
        else {
            assert!(false, "supported instance count was rejected");
            return;
        };
        assert_eq!(required, offset);
        let Ok(counters) =
            renderer.render_world_layers(&surfaces, &sprites[..sprite_count], [0.0; 4])
        else {
            assert!(false, "supported instance frame was rejected");
            return;
        };
        assert_eq!(counters.draw_calls, 1);
        assert_eq!(renderer.instances.capacity(), expected_capacity);
        assert_eq!(
            counters.gpu_buffer_bytes,
            expected_capacity * std::mem::size_of::<Sprite>()
        );
        submitted_frame(&renderer).await;
    }
    renderer.device.destroy();
    assert!(instance_buffer::required_instance_count(instance_buffer::MAX_CAPACITY, 0).is_ok());
    assert!(
        instance_buffer::required_instance_count(instance_buffer::MAX_CAPACITY + 1, 0).is_err()
    );
}

/// A macrotask, rather than a resolved Promise's microtask: output scraping
/// must be able to run even when the test executor has more ready work.
#[cfg(test)]
async fn browser_turn() {
    use std::{cell::Cell, rc::Rc, task::Poll};
    let done = Rc::new(Cell::new(false));
    let mut scheduled = false;
    std::future::poll_fn(|context| {
        if done.get() {
            return Poll::Ready(());
        }
        if !scheduled {
            scheduled = true;
            let done = done.clone();
            let waker = context.waker().clone();
            let callback = wasm_bindgen::closure::Closure::once_into_js(move || {
                done.set(true);
                waker.wake();
            });
            web_sys::window()
                .unwrap()
                .set_timeout_with_callback_and_timeout_and_arguments_0(callback.unchecked_ref(), 0)
                .unwrap();
        }
        Poll::Pending
    })
    .await;
}

/// Finish each submitted pressure frame before submitting the next one; retain
/// all surface/object/ring/grid counts and every capacity and byte assertion.
#[cfg(test)]
async fn submitted_frame(renderer: &Renderer) {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        task::Poll,
    };
    let done = Arc::new(AtomicBool::new(false));
    let mut scheduled = false;
    std::future::poll_fn(|context| {
        if done.load(Ordering::Acquire) {
            return Poll::Ready(());
        }
        if !scheduled {
            scheduled = true;
            let done = done.clone();
            let waker = context.waker().clone();
            renderer.queue.on_submitted_work_done(move || {
                done.store(true, Ordering::Release);
                waker.wake();
            });
        }
        Poll::Pending
    })
    .await;
}

#[wasm_bindgen_test]
fn terrain_instance_sentinel_cannot_match_atlas_uv_rectangles() {
    let regular_atlas_frame = Sprite {
        position: [0.0; 2],
        radius: [1.0; 2],
        color: [1.0; 4],
        uv: [0.1, 0.2, 0.3, 0.4],
        depths: [0.0; 4],
        terrain_blend: [[0.0; 4]; 2],
        pages: [0, 0, 0, 0],
    };
    let horizontally_flipped_atlas_frame = Sprite {
        uv: [0.4, 0.2, -0.3, 0.4],
        ..regular_atlas_frame
    };
    let triangle = ProjectedSurfaceTriangle {
        appearance: 0,
        floor_strengths: None,
        mix: [0; 6],
        points: [
            surface_point([0.0, 0.0]),
            surface_point([128.0, 0.0]),
            surface_point([64.0, 64.0]),
        ],
        color: [0.2, 0.3, 0.4],
        tile: [0, 0],
        material: 0,
        texture_mode: 1,
        tint: 4,
        texture_uv: Some(crate::AtlasAddress {
            page: 0,
            uv: [0.1, 0.2, 0.3, 0.4],
        }),
        texture_blend: None,
        texture_tile: [0; 2],
        texture_materials: None,
        flags: crate::surface_mesh::ProjectedSurfaceTriangle::flags(false, true, 0),
        order: 0,
    };
    let terrain = surface_instance(&triangle, [256.0, 128.0], 0.0);

    assert!(regular_atlas_frame.color[3] >= 0.0);
    assert!(horizontally_flipped_atlas_frame.color[3] >= 0.0);
    assert!(terrain.color[3] < 0.0);
    assert_eq!(terrain.uv, [0.1, 0.2, 0.3, 0.4]);
    assert_eq!(terrain.position, [-1.0, 1.0]);
    assert_eq!(terrain.radius, [0.0, 1.0]);
    assert_eq!(terrain.color[..2], [-0.5, 0.0]);
}

#[wasm_bindgen_test]
fn depth_buffer_encoding_places_the_nearest_world_surface_first() {
    let mut background = solid_sprite();
    background.depths = [-2.0; 4];
    let mut foreground = solid_sprite();
    foreground.depths = [2.0; 4];
    let mut instances = [background, foreground];

    normalize_depths(&mut instances);

    assert_eq!(instances[0].depths[0], 1.0);
    assert_eq!(instances[1].depths[0], 0.0);
}

#[wasm_bindgen_test]
fn surface_instances_preserve_each_projected_vertex_depth() {
    let mut triangle = capacity_surface();
    triangle.points[0].world = [0.0, 0.0, 0.0];
    triangle.points[1].world = [0.0, 0.0, 1.0];
    triangle.points[2].world = [0.0, 0.0, 2.0];

    let instance = surface_instance(&triangle, [64.0, 64.0], 0.0);

    assert_eq!(instance.depths, [0.0, 2.0, 4.0, 0.0]);
}

#[wasm_bindgen_test]
fn cliff_skirts_depth_behind_walkable_surface_at_an_exact_tie() {
    let mut skirt = capacity_surface();
    skirt.flags =
        crate::surface_mesh::ProjectedSurfaceTriangle::flags(true, skirt.pickable(), skirt.road());
    for point in &mut skirt.points {
        point.world = [4.0, 8.0, 0.0];
    }

    let instance = surface_instance(&skirt, [64.0, 64.0], 12.0);

    assert_eq!(instance.depths, [-0.01, -0.01, -0.01, 0.0]);
}

#[wasm_bindgen_test]
fn overlay_only_depths_remain_finite_without_world_geometry() {
    let mut overlay = solid_sprite();
    overlay.depths = [f32::INFINITY; 4];
    let mut instances = [overlay];

    normalize_depths(&mut instances);

    assert_eq!(instances[0].depths, [0.0; 4]);
}

#[wasm_bindgen_test]
fn flat_background_remains_behind_units_and_overlay_with_or_without_geometry() {
    let mut background = solid_sprite();
    background.depths = [f32::NEG_INFINITY; 4];
    let mut overlay = solid_sprite();
    overlay.depths = [f32::INFINITY; 4];
    let mut instances = [background, solid_sprite(), overlay];
    normalize_depths(&mut instances);
    assert_eq!(instances[0].depths, [1.0; 4]);
    assert_eq!(instances[1].depths, [0.5; 4]);
    assert_eq!(instances[2].depths, [0.0; 4]);
    let mut backgrounds = [background, overlay];
    normalize_depths(&mut backgrounds);
    assert_eq!(backgrounds[0].depths, [1.0; 4]);
    assert_eq!(backgrounds[1].depths, [0.0; 4]);
}

fn surface_point(screen: [f64; 2]) -> crate::surface_mesh::SurfacePoint {
    crate::surface_mesh::SurfacePoint {
        world: [0.0, 0.0, 0.0],
        screen: ScreenPoint {
            x: screen[0],
            y: screen[1],
        },
    }
}

fn capacity_surface() -> ProjectedSurfaceTriangle {
    ProjectedSurfaceTriangle {
        appearance: 0,
        floor_strengths: None,
        mix: [0; 6],
        points: [
            surface_point([0.0, 0.0]),
            surface_point([64.0, 0.0]),
            surface_point([32.0, 64.0]),
        ],
        color: [0.2, 0.3, 0.4],
        tile: [0, 0],
        material: 0,
        texture_mode: 4,
        tint: 0,
        texture_uv: Some(crate::AtlasAddress {
            page: 0,
            uv: [0.1, 0.2, 0.3, 0.4],
        }),
        texture_blend: None,
        texture_tile: [0; 2],
        texture_materials: None,
        flags: crate::surface_mesh::ProjectedSurfaceTriangle::flags(false, true, 0),
        order: 0,
    }
}

fn solid_sprite() -> Sprite {
    Sprite {
        position: [0.0, 0.0],
        radius: [0.01, 0.01],
        color: [1.0; 4],
        uv: [0.0, 0.0, 0.1, 0.1],
        depths: [0.0; 4],
        terrain_blend: [[0.0; 4]; 2],
        pages: [0, 0, 0, 0],
    }
}

#[wasm_bindgen_test]
fn sprite_array_page_abi_preserves_offsets_reserved_zero_and_instance_ceiling() {
    assert_eq!(std::mem::size_of::<Sprite>(), 112);
    assert_eq!(std::mem::offset_of!(Sprite, position), 0);
    assert_eq!(std::mem::offset_of!(Sprite, radius), 8);
    assert_eq!(std::mem::offset_of!(Sprite, color), 16);
    assert_eq!(std::mem::offset_of!(Sprite, uv), 32);
    assert_eq!(std::mem::offset_of!(Sprite, depths), 48);
    assert_eq!(std::mem::offset_of!(Sprite, terrain_blend), 64);
    assert_eq!(std::mem::offset_of!(Sprite, pages), 96);
    assert_eq!(solid_sprite().pages, [0; 4]);
    assert_eq!(
        surface_instance(&capacity_surface(), [64.0; 2], 0.0).pages[3],
        0
    );
    assert_eq!(
        instance_buffer::MAX_CAPACITY,
        64 * 1024 * 1024 / std::mem::size_of::<Sprite>()
    );
}

#[wasm_bindgen_test]
fn contour_stats_count_eligible_units_occluders_span_and_frame_kinds() {
    let at = |depth: f32, flag: u32| {
        let mut sprite = solid_sprite();
        sprite.depths = [depth; 4];
        sprite.pages[3] |= flag;
        sprite
    };
    let mut terrain = at(40.0, Sprite::OCCLUDER | Sprite::UNIT_CONTOUR);
    terrain.color[3] = -1.0; // Terrain packets are never counted.
    let mut frame = [
        at(-2.0, Sprite::UNIT_CONTOUR),
        at(0.0, Sprite::UNIT_CONTOUR),
        at(8.0, Sprite::OCCLUDER),
        at(f32::NAN, 0),
        terrain,
    ];
    let stats = normalize_depths_with_stats(&mut frame);
    assert_eq!((stats.contours, stats.occluder_count), (2, 1));
    assert_eq!(stats.span, 42.0);
    assert!(stats.effects());
    let mut lone = [at(1.0, Sprite::UNIT_CONTOUR)];
    let plain = normalize_depths_with_stats(&mut lone);
    assert!(!plain.effects());
    let mut totals = ContourStats::default();
    totals.record(stats);
    totals.record(plain);
    totals.record(plain);
    assert_eq!((totals.effect_frames, totals.plain_frames), (1, 2));
    assert_eq!((totals.contour_instances, totals.depth_span), (1, 0.0));
}

#[wasm_bindgen_test]
fn one_distant_outlier_depth_does_not_merge_unit_and_occluder_depths() {
    // Depths are normalized over the whole frame before a 24-bit depth buffer.
    // Even a 100k-tile outlier keeps 0.5-tile neighbours distinct in f32/24 bit.
    let mut unit = solid_sprite();
    unit.depths = [10.0; 4];
    let mut tree = solid_sprite();
    tree.depths = [9.5; 4];
    let mut far = solid_sprite();
    far.depths = [100_000.0; 4];
    let mut frame = [unit, tree, far];
    normalize_depths_with_stats(&mut frame);
    let quantized = |d: f32| (d * 16_777_215.0).round();
    assert_ne!(quantized(frame[0].depths[0]), quantized(frame[1].depths[0]));
}
