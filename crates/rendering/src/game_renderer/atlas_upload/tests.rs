use super::*;
use crate::game_renderer::canvas_depth::CanvasPresentation;
use wasm_bindgen::JsCast;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn streamed_pages_reach_canvas_in_order_and_replace_the_atlas_only_on_finish() {
    let document = web_sys::window().unwrap().document().unwrap();
    let canvas: web_sys::HtmlCanvasElement = document
        .create_element("canvas")
        .unwrap()
        .dyn_into()
        .unwrap();
    let context = canvas
        .get_context("2d")
        .unwrap()
        .unwrap()
        .dyn_into()
        .unwrap();
    let mut renderer = GameRenderer::Canvas {
        canvas,
        context,
        atlas: [None, None, None, None],
        source_atlas: {
            let mut atlas = CanvasAtlas::new(crate::GAME_ATLAS_PAGES);
            atlas.write(0, [0; 2], [1; 2], &[9; 4], 1);
            atlas
        },
        presentation: CanvasPresentation::new(128, 128),
    };
    assert!(
        renderer.begin_game_atlas(264).is_err(),
        "reject layer counts before 32-bit byte-size multiplication"
    );
    let mut upload = renderer.begin_game_atlas(crate::GAME_ATLAS_PAGES).unwrap();
    upload.page_buffer(0).unwrap()[0] = 1;
    renderer.write_game_atlas_page(&mut upload, 0).unwrap();
    // Out-of-order and unfinished uploads never disturb the old atlas.
    assert!(upload.page_buffer(2).is_err());
    assert!(renderer.write_game_atlas_page(&mut upload, 1).is_err());
    assert!(renderer.finish_game_atlas(upload).is_err());
    let GameRenderer::Canvas { source_atlas, .. } = &renderer else {
        unreachable!()
    };
    assert_eq!(source_atlas.texel(0, 0, 0), [9; 4]);
    let mut upload = renderer.begin_game_atlas(10).unwrap();
    assert!(upload.page_buffer(10).is_err());
    for layer in 0..10 {
        upload.page_buffer(layer).unwrap()[0] = layer as u8 + 1;
        renderer.write_game_atlas_page(&mut upload, layer).unwrap();
    }
    renderer.finish_game_atlas(upload).unwrap();
    let GameRenderer::Canvas { source_atlas, .. } = &renderer else {
        unreachable!()
    };
    assert_eq!(source_atlas.pages(), 10);
    for layer in 0..10 {
        assert_eq!(source_atlas.texel(layer, 0, 0)[0], layer as u8 + 1);
    }
}

#[wasm_bindgen_test]
fn canvas_subrectangles_match_flat_rgba_and_empty_blocks_return_to_zero_cost() {
    use crate::{GAME_ATLAS_PAGE_BYTES, GAME_ATLAS_SIDE};
    let mut atlas = CanvasAtlas::new(16);
    let empty = atlas.resident_bytes();
    assert_eq!(empty, 16 * 128 * 256 * size_of::<usize>() + 2 * 2048 * 4);
    let mut flat = vec![0; GAME_ATLAS_PAGE_BYTES];
    for (n, (xy, size)) in [
        ([0, 0], [205, 3]),
        ([15, 1], [51, 15]),
        ([2047, 2047], [1, 1]),
        ([1983, 2015], [65, 33]),
        ([16, 8], [32, 8]),
        ([17, 7], [1, 2]),
    ]
    .into_iter()
    .enumerate()
    {
        let bytes = (size[0] * size[1] * 4) as usize;
        let pixels: Vec<_> = (0..bytes)
            .map(|i| if n == 4 { 0 } else { (i * 13 + n + 1) as u8 })
            .collect();
        atlas.write(0, xy, size, &pixels, size[0] as usize);
        patch::copy_rows(&mut flat, xy, size, &pixels);
        assert_eq!(atlas.directory(), &flat[..2048 * 2 * 4]);
    }
    assert_eq!(atlas.page(0).unwrap(), flat);
    assert_eq!(atlas.texel(0, 2047, 2047), flat[flat.len() - 4..]);
    assert_eq!(atlas.texel(1, 2047, 2047), [0; 4]);
    assert_eq!(atlas.texel(u32::MAX, 0, 0), [0; 4]);
    assert!(atlas.resident_bytes() > empty);
    flat.fill(0);
    atlas.write(
        0,
        [0; 2],
        [GAME_ATLAS_SIDE; 2],
        &flat,
        GAME_ATLAS_SIDE as usize,
    );
    assert_eq!(atlas.resident_bytes(), empty);
    assert_eq!(atlas.page(0).unwrap(), flat);
}

#[wasm_bindgen_test]
async fn canvas_source_batches_keep_masks_and_terrain_across_headers_and_growth() {
    use crate::GAME_ATLAS_PAGE_BYTES;
    let document = web_sys::window().unwrap().document().unwrap();
    let canvas: web_sys::HtmlCanvasElement = document
        .create_element("canvas")
        .unwrap()
        .dyn_into()
        .unwrap();
    document.body().unwrap().append_child(&canvas).unwrap();
    let (mut renderer, canvas) = GameRenderer::new_with_backend(canvas, Some("canvas"))
        .await
        .unwrap();
    let mut upload = renderer.begin_source_atlas(16, 8).unwrap();
    assert!(upload.resident_buffer().is_none());
    let mut colour = vec![0; GAME_ATLAS_PAGE_BYTES];
    let mut mask = vec![0; GAME_ATLAS_PAGE_BYTES];
    let copy = AtlasSourceCopy {
        source: [2031, 2045],
        destination: [15, 7],
        size: [17, 3],
        colour: 2,
        mask: Some(5),
    };
    for (i, start) in [
        GAME_ATLAS_PAGE_BYTES - (2 * 2048 + 17) * 4,
        GAME_ATLAS_PAGE_BYTES - 4,
    ]
    .into_iter()
    .enumerate()
    {
        colour[start..start + 4].copy_from_slice(&[50, 90, 0, 170 + i as u8]);
        mask[start..start + 4].copy_from_slice(&[3, 51, 80, 120 + i as u8]);
    }
    let invalid = AtlasSourceCopy {
        destination: [16, 1],
        ..copy
    };
    assert!(
        renderer
            .write_game_atlas_source(&mut upload, &colour, Some(&mask), &[copy, invalid])
            .is_err()
    );
    let promise = renderer
        .write_game_atlas_source(&mut upload, &colour, Some(&mask), &[copy])
        .unwrap();
    GameRenderer::atlas_source_ready(promise).await.unwrap();
    for layer in [0, 2, 8] {
        let page = upload.page_buffer(layer).unwrap();
        page[..4].fill(255);
        renderer.write_game_atlas_page(&mut upload, layer).unwrap();
    }
    renderer.finish_game_atlas(upload).unwrap();
    let before = renderer.memory_usage()[2].1;
    assert!(before < 3 * 1024 * 1024);
    renderer.grow_game_atlas(32).unwrap();
    renderer
        .update_game_atlas(0, [2047, 1], [1, 1], &[1, 2, 3, 4])
        .unwrap();
    assert!(
        renderer
            .update_game_atlas(32, [0; 2], [1; 2], &[1; 4])
            .is_err()
    );
    assert!(
        renderer
            .update_game_atlas(2, [2047, 0], [2, 1], &[1; 8])
            .is_err()
    );
    let GameRenderer::Canvas { source_atlas, .. } = &renderer else {
        unreachable!()
    };
    assert_eq!(source_atlas.pages(), 32);
    assert_eq!(source_atlas.directory()[16380..], [1, 2, 3, 4]);
    assert_eq!(source_atlas.texel(0, 2047, 1), [1, 2, 3, 4]);
    assert_eq!(source_atlas.texel(2, 0, 0), [255; 4]);
    assert_eq!(source_atlas.texel(2, 15, 7), [50, 90, 0, 170]);
    assert_eq!(source_atlas.texel(2, 31, 9), [50, 90, 0, 171]);
    assert_eq!(source_atlas.texel(5, 15, 7), [3, 51, 80, 120]);
    assert_eq!(source_atlas.texel(5, 31, 9), [3, 51, 80, 121]);
    assert_eq!(source_atlas.texel(5, 16, 8), [0; 4]);
    canvas.remove();
}
