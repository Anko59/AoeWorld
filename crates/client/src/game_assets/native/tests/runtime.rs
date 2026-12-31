use super::*;
use wasm_bindgen::JsCast;

#[wasm_bindgen_test]
async fn verified_native_chunks_upload_on_demand_and_resident_cells_do_not_upload_again() {
    const SHADOW_ALPHA: u8 = 77;
    let planes = [
        vec![117, 120, 115, 128],
        vec![7, 0, 0, 119],
        vec![0, 0, 0, SHADOW_ALPHA],
    ];
    let bytes = compressed::encode_frame([1, 1], planes.each_ref().map(Vec::as_slice)).unwrap();
    let chunk = FrameChunk::from_bytes("frames-0000.bin".into(), &bytes).unwrap();
    let mut native = NativeFrames::new(vec![chunk], vec![cell(0, bytes.len() as u32)], 8).unwrap();
    // One pair exercises the production residency/upload path with bounded
    // synthetic Canvas storage; constructor tests cover the normal four pairs.
    native.cache = FrameCache::new(8, 1, 64).unwrap();
    let (mut renderer, canvas) = canvas_atlas(&native).await;
    let mut art = empty_art();
    let (changed, requests) = native
        .update(&[1], &[], &[], &mut art, &mut renderer)
        .unwrap();
    assert!(!changed);
    assert_eq!(requests.len(), 1);
    assert!(art.resident[0].is_none());
    native.accept(0, bytes).unwrap();
    let (changed, requests) = native
        .update(&[1], &[], &[], &mut art, &mut renderer)
        .unwrap();
    assert!(changed);
    assert!(requests.is_empty());
    let address = art.resident[0].unwrap();
    assert_eq!(address.page, 8);
    assert_eq!(
        art.resident_shadows,
        [1],
        "the uploaded cell casts a shadow"
    );
    let aoe_rendering::GameRenderer::Canvas { source_atlas, .. } = &renderer else {
        unreachable!()
    };
    assert_eq!(source_atlas.texel(8, 2, 2), [117, 120, 115, 187]);
    // The aligned mask retains the ramp, weight, base alpha, and shadow alpha.
    assert_eq!(source_atlas.texel(9, 2, 2), [7, 119, 128, SHADOW_ALPHA]);
    let (changed, requests) = native
        .update(&[1], &[], &[], &mut art, &mut renderer)
        .unwrap();
    assert!(!changed);
    assert!(requests.is_empty());
    assert_eq!(art.resident[0], Some(address));
    // The camera leaves these sprites. The atlas can reuse their pixels on
    // return without keeping the download for every view we have visited.
    native
        .update(&[], &[], &[], &mut art, &mut renderer)
        .unwrap();
    assert_eq!(native.memory_usage(&art)[0], 0);
    let (changed, requests) = native
        .update(&[1], &[], &[], &mut art, &mut renderer)
        .unwrap();
    assert!(!changed && requests.is_empty());
    assert_eq!(art.resident[0], Some(address));
    art.resident.clear();
    assert!(
        native
            .update(&[1], &[], &[], &mut art, &mut renderer)
            .is_err()
    );
    assert!(native.failed());
    let (changed, requests) = native
        .update(&[1], &[], &[], &mut art, &mut renderer)
        .unwrap();
    assert!(
        !changed && requests.is_empty(),
        "native failures remain observable and latched"
    );
    canvas.remove();
}

pub(super) fn empty_art() -> GameArt {
    GameArt {
        pick_masks: Default::default(),
        resident: vec![None],
        resident_shadows: Vec::new(),
        building_clocks: Vec::new(),
        environment: Default::default(),
        actors: Vec::new(),
        actor_rows: Vec::new(),
        buildings: std::array::from_fn(|_| Vec::new()),
        fishing: Default::default(),
        village: Default::default(),
        compositions: Vec::new(),
        foundation: Default::default(),
        walking: Vec::new(),
        standing: Vec::new(),
        grass: Vec::new(),
        terrain: Default::default(),
        terrain_topology: [None; 16],
        water_depth: Default::default(),
        resources: Default::default(),
        tree_shadows: Vec::new(),
        tree_families: Default::default(),
        scenery: Default::default(),
    }
}

#[wasm_bindgen_test]
async fn streamed_terrain_waits_for_its_directory_when_the_upload_queue_is_full() {
    let bytes =
        compressed::encode_frame([1, 1], [&[255, 0, 0, 255][..], &[0; 4], &[0; 4]]).unwrap();
    let chunk = FrameChunk::from_bytes("frames-0000.bin".into(), &bytes).unwrap();
    let mut native = NativeFrames::new(vec![chunk], vec![cell(0, bytes.len() as u32)], 8).unwrap();
    native.cache = FrameCache::new(8, 1, 10).unwrap();
    native.requests(&[1]).unwrap();
    native.accept(0, bytes).unwrap();
    let document = web_sys::window().unwrap().document().unwrap();
    let canvas: web_sys::HtmlCanvasElement = document
        .create_element("canvas")
        .unwrap()
        .dyn_into()
        .unwrap();
    canvas.set_width(128);
    canvas.set_height(128);
    document.body().unwrap().append_child(&canvas).unwrap();
    let (mut renderer, canvas) =
        aoe_rendering::GameRenderer::new_with_backend(canvas, Some("webgpu"))
            .await
            .unwrap();
    assert_eq!(renderer.backend(), "webgpu");
    let mut upload = renderer.begin_game_atlas(10).unwrap();
    for layer in 0..10 {
        upload.page_buffer(layer).unwrap();
        renderer.write_game_atlas_page(&mut upload, layer).unwrap();
    }
    renderer.finish_game_atlas(upload).unwrap();
    async fn idle(renderer: &aoe_rendering::GameRenderer) {
        for _ in 0..500 {
            if renderer.atlas_growth_ready().unwrap() {
                return;
            }
            let wait = js_sys::Promise::new(&mut |resolve, _| {
                web_sys::window()
                    .unwrap()
                    .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 10)
                    .unwrap();
            });
            wasm_bindgen_futures::JsFuture::from(wait).await.unwrap();
        }
        panic!("WebGPU queue never retired");
    }
    idle(&renderer).await;
    let mut art = empty_art();
    art.terrain[0] = vec![GameFrame {
        stream: 1,
        atlas: AtlasAddress::WHITE,
        size: [1.0; 2],
        anchor: [0.0; 2],
    }];
    art.terrain_topology[0] = Some(aoe_rendering::TerrainTopology::Dds {
        size: [256; 2],
        period: [1; 2],
        level: 0,
    });
    for _ in 0..aoe_rendering::MAX_GAME_ATLAS_PAGES - 2 {
        renderer
            .update_game_atlas(2, [3, 3], [1, 1], &[0; 4])
            .unwrap();
    }
    native
        .update(&[1], &[], &[], &mut art, &mut renderer)
        .unwrap();
    assert!(art.resident[0].is_some());
    assert!(
        !native.ready(),
        "new terrain addresses cannot publish before the directory"
    );
    assert!(native.directory.is_empty());
    idle(&renderer).await;
    native
        .update(&[1], &[], &[], &mut art, &mut renderer)
        .unwrap();
    assert!(native.ready());
    assert_eq!(
        native.directory,
        aoe_rendering::terrain_directory_rows(&art).unwrap()
    );
    canvas.remove();
}

async fn canvas_atlas(
    native: &NativeFrames,
) -> (aoe_rendering::GameRenderer, web_sys::HtmlCanvasElement) {
    let document = web_sys::window().unwrap().document().unwrap();
    let canvas: web_sys::HtmlCanvasElement = document
        .create_element("canvas")
        .unwrap()
        .dyn_into()
        .unwrap();
    document.body().unwrap().append_child(&canvas).unwrap();
    let (mut renderer, canvas) =
        aoe_rendering::GameRenderer::new_with_backend(canvas, Some("canvas"))
            .await
            .unwrap();
    let mut upload = renderer
        .begin_game_atlas(u32::from(native.layer_count()))
        .unwrap();
    for layer in 0..u32::from(native.layer_count()) {
        upload.page_buffer(layer).unwrap();
        renderer.write_game_atlas_page(&mut upload, layer).unwrap();
    }
    renderer.finish_game_atlas(upload).unwrap();
    (renderer, canvas)
}

#[wasm_bindgen_test]
async fn review_eviction_releases_differently_sized_mask() {
    let bytes = compressed::encode_frame([1, 1], [&[255; 4][..], &[0; 4], &[0; 4]]).unwrap();
    let chunk = FrameChunk::from_bytes("frames-0000.bin".into(), &bytes).unwrap();
    let small = cell(0, bytes.len() as u32);
    let mut native = NativeFrames::new(
        vec![chunk],
        vec![
            small,
            Cell {
                size: [60; 2],
                ..small
            },
        ],
        8,
    )
    .unwrap();
    native.cache = FrameCache::new(8, 1, 10).unwrap();
    let (mut renderer, canvas) = canvas_atlas(&native).await;
    let mut art = empty_art();
    let empty = renderer.memory_usage()[2].1;
    for layer in [8, 9] {
        renderer
            .update_game_atlas(layer, [0; 2], [64; 2], &[255; 64 * 64 * 4])
            .unwrap();
    }
    assert_eq!(renderer.memory_usage()[2].1, empty + 2 * 64 * 64 * 4);
    // Each 60px cell plus two pixels on every edge fills a 64px square.
    // Cell two is the oldest unprotected slot.
    for key in 2..=1025 {
        native.cache.reserve(key, [60; 2], false, false).unwrap();
    }
    art.resident.push(Some(AtlasAddress {
        page: 8,
        uv: [2. / 2048., 2. / 2048., 60. / 2048., 60. / 2048.],
    }));
    art.pick_masks
        .note_tile([8, 2, 2, 60, 60], &[255; 14400], 60, [0, 0]);
    native.requests(&[1]).unwrap();
    native.accept(0, bytes).unwrap();
    native
        .update(&[1], &[], &[], &mut art, &mut renderer)
        .unwrap();
    assert!(art.resident[1].is_none());
    assert!(art.resident[0].is_some());
    assert_eq!(art.pick_masks.bytes(), 1);
    // Both old planes beyond the new 32px tile go away, even if the
    // replacement never overwrites that part of the old reservation.
    assert!(renderer.memory_usage()[2].1 <= empty + 2 * 32 * 32 * 4);
    let aoe_rendering::GameRenderer::Canvas { source_atlas, .. } = &renderer else {
        unreachable!()
    };
    for page in [8, 9] {
        assert_eq!(source_atlas.texel(page, 63, 63), [0; 4]);
    }
    canvas.remove();
}

#[wasm_bindgen_test]
fn shared_ground_streams_leave_the_queue_together() {
    let mut art = empty_art();
    for slot in 0..2 {
        art.terrain[slot] = vec![GameFrame {
            stream: slot as u32 + 1,
            atlas: AtlasAddress::WHITE,
            size: [1.0; 2],
            anchor: [0.0; 2],
        }];
    }
    let mut sheets = colours::Colours::default();
    assert!(sheets.wanted(&art).filter(|&id| id == 1).count() > 1);
    sheets.note(1, &[10, 20, 30, 255]);
    assert_eq!(sheets.wanted(&art).collect::<Vec<_>>(), vec![2, 2, 2]);
    let window = web_sys::window().unwrap();
    let key = JsValue::from_str("aoeGroundColours");
    let old = js_sys::Reflect::get(&window, &key).unwrap();
    sheets.note(2, &[50, 60, 70, 255]);
    let loaded = js_sys::Reflect::get(&window, &key).unwrap();
    js_sys::Reflect::set(&window, &key, &old).unwrap();
    let grass = js_sys::Reflect::get(&loaded, &JsValue::from_str("0")).unwrap();
    assert_eq!(js_sys::Array::from(&grass).get(1).as_f64(), Some(20.0));
    assert_eq!(sheets.wanted(&art).count(), 0);
}
