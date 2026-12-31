use super::*;
use aoe_assets::pack::{
    compressed,
    frame_chunks::{FrameChunk, FrameLocation},
};
use wasm_bindgen_test::wasm_bindgen_test;
#[path = "tests/recovery.rs"]
mod recovery;
#[path = "tests/runtime.rs"]
mod runtime;

#[wasm_bindgen_test]
fn native_reuse_requires_recent_visible_reloads_in_volume() {
    let mut reuse = reuse::Reuse::default();
    assert_eq!(reuse.metadata_bytes(), 0);
    for id in 1..=64 {
        assert!(!reuse.visible(id, 1 << 20, 10.0));
        reuse.evict(id, 10.0);
    }
    let bytes = reuse.metadata_bytes();
    assert!(bytes > 0 && bytes <= 64 * 1024);
    // No false hits from a collision or a single repeated large frame.
    reuse.evict(4097, 11.0);
    assert!(!reuse.visible(1, 1 << 20, 100.0));
    for _ in 0..64 {
        assert!(!reuse.visible(4097, 1 << 20, 100.0));
    }
    for id in 2..=33 {
        assert!(!reuse.visible(id, 32768, 6400.0));
    }
    assert!(reuse.visible(34, 3 * 1024 * 1024, 6450.0));
    // Old bursts cannot accumulate. The table still has an unconsumed key.
    assert!(!reuse.visible(35, 4 * 1024 * 1024, 9800.0));
    for id in 1..=5000 {
        reuse.evict(id, 9900.0);
    }
    assert_eq!(reuse.metadata_bytes(), bytes);
    for id in 4900..=5000 {
        assert!(!reuse.visible(id, 4 * 1024 * 1024, 22000.0));
    }
}

#[wasm_bindgen_test]
fn native_identity_keeps_every_pixel_input_and_first_semantic_number() {
    let mut value = manifest::fixture();
    value["frames"] = serde_json::Value::Array(vec![value["frames"][0].clone(); 5]);
    let mut manifest: Manifest = serde_json::from_value(value).unwrap();
    manifest.chunks = vec![FrameChunk {
        file: "frames-0000.bin".into(),
        hash: "a".repeat(64),
        bytes: 1024,
    }];
    manifest.frames[0].native = Some(FrameLocation {
        chunk: 0,
        offset: 0,
        length: 64,
    });
    for index in 1..5 {
        let location = manifest.frames[0].native;
        let frame = &mut manifest.frames[index];
        frame.native = location;
        match index {
            1 => frame.native.as_mut().unwrap().offset = 64,
            2 => frame.native.as_mut().unwrap().length = 65,
            3 => frame.width += 1,
            _ => frame.height += 1,
        }
    }
    let selected = [4, 0, 3, 1, 2, 4, 0, 0, 0];
    let mut ranges = vec![None; aoe_assets::catalog::units::Pose::NeutralSheepStand as usize + 1];
    *ranges.last_mut().unwrap() = Some(8..9);
    let mut records = selected
        .iter()
        .map(|&i| placement::record(&manifest.frames[i], Placement::default()))
        .collect::<Vec<_>>();
    let native = prepare(
        &manifest,
        (&selected, &[]),
        &[true, true, true, true, true, true, true, false, true],
        &ranges,
        [65, 145, 245],
        &[Placement::default(); 9],
        &mut records,
    )
    .unwrap()
    .unwrap();
    assert_eq!(native.len(), 7);
    assert_eq!(
        records.iter().map(|r| r.stream).collect::<Vec<_>>(),
        [1, 2, 3, 4, 5, 1, 2, 6, 7]
    );
}

#[wasm_bindgen_test]
fn native_selection_shares_payloads_without_merging_semantic_geometry_or_mask_modes() {
    let mut value = manifest::fixture();
    value["chunks"] =
        serde_json::json!([{"file":"frames-0000.bin","hash":"a".repeat(64),"bytes":64}]);
    value["frames"][0]["native"] = serde_json::json!({"chunk":0,"offset":0,"length":64});
    let mut second = value["frames"][0].clone();
    second["frame"] = 1.into();
    second["anchor_x"] = 80.into();
    value["frames"].as_array_mut().unwrap().push(second);
    let manifest: Manifest = serde_json::from_value(value).unwrap();
    let mut records = manifest
        .frames
        .iter()
        .map(|frame| placement::record(frame, Placement::default()))
        .collect::<Vec<_>>();
    let native = prepare(
        &manifest,
        (&[0, 1], &[]),
        &[true, true],
        &[],
        [65, 145, 245],
        &[Placement::default(); 2],
        &mut records,
    )
    .unwrap()
    .unwrap();
    assert_eq!(native.len(), 1);
    assert_eq!((records[0].stream, records[1].stream), (1, 1));
    assert_eq!(records[0].anchor, [1.0, 2.0]);
    assert_eq!(records[1].anchor, [80.0, 2.0]);
    let native = prepare(
        &manifest,
        (&[0, 1], &[]),
        &[true, false],
        &[],
        [65, 145, 245],
        &[Placement::default(); 2],
        &mut records,
    )
    .unwrap()
    .unwrap();
    assert_eq!(native.len(), 2);
    assert_ne!(records[0].stream, records[1].stream);
}

#[wasm_bindgen::prelude::wasm_bindgen(inline_js = "
let native_original_fetch, native_last_request;
export function native_response(bytes,declared) {
 native_original_fetch=window.fetch;
 const payload=bytes.slice(); native_last_request='';
 window.fetch=async(url, options)=>{
   native_last_request=String(url)+' '+(options?.cache ?? 'default');
   return new Response(payload.slice(),{status:200,headers:{'Content-Length':String(declared)}});
 };
}
export function native_request_policy(){return native_last_request;}
export function native_restore_fetch(){window.fetch=native_original_fetch;}
")]
extern "C" {
    fn native_response(bytes: &[u8], declared: u32);
    fn native_restore_fetch();
    fn native_request_policy() -> String;
}

#[wasm_bindgen_test]
async fn native_fetch_enforces_declared_and_streamed_bytes_before_acceptance() {
    for (bytes, declared, expected, valid) in [
        (vec![1, 2, 3], 3, 3, true),
        (vec![1, 2, 3, 4], 3, 3, false),
        (vec![1, 2], 3, 3, false),
        (vec![1, 2, 3], 4, 3, false),
    ] {
        native_response(&bytes, declared);
        let result = fetch_chunk("frames-0000.bin", expected, &"a".repeat(64), false).await;
        native_restore_fetch();
        assert_eq!(result.is_ok(), valid);
        if valid {
            assert_eq!(result.unwrap().to_vec(), bytes);
        }
    }
}

fn cell(chunk: u16, length: u32) -> Cell {
    Cell {
        location: FrameLocation {
            chunk,
            offset: 0,
            length,
        },
        size: [1, 1],
        owned: true,
        team: [65, 145, 245],
    }
}

#[wasm_bindgen_test]
fn native_requests_share_chunks_and_bound_concurrent_bytes_before_fetching() {
    let chunks: Vec<_> = (0..16)
        .map(|i| FrameChunk {
            file: format!("frames-{i:04}.bin"),
            hash: "a".repeat(64),
            bytes: 20 * 1024 * 1024,
        })
        .collect();
    let cells = (0..16).map(|i| cell(i, 64)).collect();
    let mut native = NativeFrames::new(chunks, cells, 8).unwrap();
    assert_eq!(native.layer_count(), 16);
    assert_eq!(native.requests(&[1, 1, 2, 3, 4, 5]).unwrap(), vec![0, 1, 2]);
    assert!(native.requests(&[1, 2, 3, 4, 5]).unwrap().is_empty());
    assert!(native.requests(&[17]).is_err());
}

#[wasm_bindgen_test]
fn wanted_chunks_larger_than_the_encoded_budget_still_make_forward_progress() {
    let bytes = 20 * 1024 * 1024;
    let chunks = (0..8)
        .map(|i| FrameChunk {
            file: format!("frames-{i:04}.bin"),
            hash: "a".repeat(64),
            bytes: bytes as u32,
        })
        .collect();
    let cells = (0..8).map(|i| cell(i, 64)).collect();
    let mut native = NativeFrames::new(chunks, cells, 8).unwrap();
    // Request policy only: payload validation/decode is tested separately.
    for i in 0..4 {
        native.encoded[i] = Some(Encoded {
            bytes: vec![0; bytes],
            touched: i as u64 + 1,
            expires: None,
        });
    }
    native.clock = 4;
    let requests = native.requests(&(1..=8).collect::<Vec<_>>()).unwrap();
    assert_eq!(
        requests,
        [4, 5, 6],
        "wanted data must not pin the encoded budget forever"
    );
    assert!(native.cached_bytes() + native.inflight_bytes() <= ENCODED_BYTES);
    assert!(native.inflight_bytes() <= INFLIGHT_BYTES);
    assert!(native.inflight.len() <= MAX_REQUESTS);
    assert!(
        native.encoded[3].is_some(),
        "retain the most recently used chunk"
    );
}

#[wasm_bindgen_test]
fn native_chunks_verify_payload_and_dimensions_before_the_frame_can_be_uploaded() {
    let planes = [
        vec![117, 120, 115, 128],
        vec![7, 0, 0, 119],
        vec![0, 0, 0, 77],
    ];
    let bytes = compressed::encode_frame([1, 1], planes.each_ref().map(Vec::as_slice)).unwrap();
    let chunk = FrameChunk::from_bytes("frames-0000.bin".into(), &bytes).unwrap();
    let mut native = NativeFrames::new(vec![chunk], vec![cell(0, bytes.len() as u32)], 8).unwrap();
    assert!(native.decode(1).unwrap().is_none());
    assert_eq!(native.requests(&[1]).unwrap(), vec![0]);
    let mut tampered = bytes.clone();
    tampered[0] ^= 1;
    assert_eq!(
        native.accept(0, tampered).unwrap_err().as_string().unwrap(),
        "invalid frame chunk at byte 0: native chunk length or hash mismatch"
    );
    native.accept(0, bytes).unwrap();
    assert_eq!(native.decode(1).unwrap().unwrap(), planes);
    native.cells[0].size = [2, 1];
    assert_eq!(
        native.decode(1).unwrap_err().as_string().unwrap(),
        "invalid frame at byte 0: compressed frame dimensions disagree"
    );
}

#[wasm_bindgen_test]
fn native_frame_validation_preserves_importer_error_context() {
    let location = FrameLocation {
        chunk: 0,
        offset: 2,
        length: 2,
    };
    let widened: aoe_assets::Error = location.slice(&[1, 2, 3]).unwrap_err().into();
    match widened {
        aoe_assets::Error::Format {
            format,
            offset,
            detail,
        } => {
            assert_eq!(
                (format, offset, detail.as_str()),
                ("frame chunk", 0, "frame outside chunk")
            );
        }
        _ => panic!("expected a contextual frame validation error"),
    }
}

#[wasm_bindgen_test]
fn native_metadata_rejects_paths_invalid_ranges_and_unbounded_layer_budgets() {
    let chunk = FrameChunk {
        file: "frames-0000.bin".into(),
        hash: "a".repeat(64),
        bytes: 64,
    };
    assert!(NativeFrames::new(vec![chunk.clone()], vec![cell(0, 65)], 8).is_err());
    assert!(NativeFrames::new(vec![chunk.clone()], vec![cell(1, 64)], 8).is_err());
    assert!(NativeFrames::new(vec![chunk.clone()], vec![cell(0, 64)], 64).is_err());
    for name in [
        "../escape.bin",
        "buildings/../escape.bin",
        "/escape.bin",
        "x\\y.bin",
        ".",
        "..",
    ] {
        let mut invalid = chunk.clone();
        invalid.file = name.into();
        assert!(
            NativeFrames::new(vec![invalid], vec![cell(0, 64)], 8).is_err(),
            "{name}"
        );
    }
}

#[wasm_bindgen_test]
fn native_upload_tiles_preserve_owner_weights_shadow_and_transparent_gutters() {
    let planes = [
        vec![117, 120, 115, 128, 0, 0, 0, 0],
        vec![7, 0, 0, 119, 0, 0, 0, 0],
        vec![0, 0, 0, 77, 0, 0, 0, 88],
    ];
    let placement = Placement {
        page: 8,
        x: 2,
        y: 2,
        width: 2,
        height: 1,
    };
    let ([colour, mask], shadow) =
        pixels::compose(&planes, placement, true, [65, 145, 245]).unwrap();
    assert!(shadow);
    let at = (2 * 32 + 2) * 4;
    assert_eq!(colour.len(), 32 * 32 * 4);
    assert_eq!(mask.len(), colour.len());
    assert_eq!(&colour[at..at + 4], &[117, 120, 115, 187]);
    assert_eq!(&mask[at..at + 8], &[7, 119, 128, 77, 0, 0, 0, 88]);
    assert_eq!(&colour[at + 4..at + 8], &[0; 4]);
    assert_eq!(&colour[..4], &[255; 4]);
    assert_eq!(&mask[..4], &[0; 4]);
    assert_eq!(&colour[4..8], &[0; 4]);
    let ([colour, mask], shadow) =
        pixels::compose(&planes, placement, false, [65, 145, 245]).unwrap();
    assert!(shadow);
    assert_eq!(&colour[at..at + 4], &[84, 136, 198, 187]);
    assert_eq!(&mask[at..at + 8], &[0, 0, 0, 77, 0, 0, 0, 88]);
    assert!(
        pixels::compose(
            &[Vec::new(), Vec::new(), Vec::new()],
            placement,
            true,
            [0; 3]
        )
        .is_err()
    );
}

#[wasm_bindgen_test]
async fn native_fetch_accepts_only_the_current_pack_component_paths() {
    for name in [
        "frames-0000.bin",
        "buildings/frames-0000.bin",
        "buildings/actors/frames-0000.bin",
    ] {
        native_response(&[1, 2, 3], 3);
        let result = fetch_chunk(name, 3, &"a".repeat(64), false).await;
        native_restore_fetch();
        assert!(result.is_ok(), "current component path rejected: {name}");
        assert_eq!(result.unwrap().to_vec(), [1, 2, 3]);
    }
    for name in [
        "actors/frames-0000.bin",
        "buildings/actors/../frames-0000.bin",
        "buildings/actors/nested/frames-0000.bin",
        "buildings/buildings/frames-0000.bin",
        "buildings/actors/frames-0000.bin?extra=1",
        "buildings/actors/frames-0000.bin#fragment",
        "buildings/actors/frames-0000.bin/extra",
    ] {
        native_response(&[1, 2, 3], 3);
        let result = fetch_chunk(name, 3, &"a".repeat(64), false).await;
        native_restore_fetch();
        assert!(result.is_err(), "unsafe component path accepted: {name}");
    }
}

#[wasm_bindgen_test]
fn downloads_follow_visible_animation_sources_and_late_hidden_responses_are_released() {
    let chunks = (0..3)
        .map(|id| FrameChunk::from_bytes(format!("frames-{id}.bin"), &[id]).unwrap())
        .collect();
    let mut native = NativeFrames::new(chunks, (0..3).map(|id| cell(id, 1)).collect(), 8).unwrap();
    native.sources.record(1, 0, 0);
    native.sources.record(2, 0, 1);
    native.sources.record(3, 1, 2);
    assert_eq!(native.requests(&[1, 2, 3]).unwrap(), vec![0, 1, 2]);
    for id in 0..3 {
        native.accept(id, vec![id as u8]).unwrap();
    }
    native.retain_demand([1].into_iter()).unwrap();
    assert!(native.encoded[0].is_some());
    assert!(
        native.encoded[1].is_some(),
        "next pose of the visible source"
    );
    assert!(native.encoded[2].is_none(), "source from the old view");
    assert_eq!(native.requests(&[3]).unwrap(), vec![2]);
    native.suspend();
    assert_eq!(native.cached_bytes(), 0);
    native.completed.borrow_mut().push((2, Ok(vec![2])));
    native.suspend();
    assert!(native.inflight.is_empty());
    assert!(native.completed.borrow().is_empty());
    assert_eq!(native.requests(&[3]).unwrap(), vec![2]);
}

#[wasm_bindgen_test]
fn shared_native_cell_does_not_keep_offscreen_animation_chunks() {
    let chunks = (0..3)
        .map(|id| FrameChunk::from_bytes(format!("frames-{id}.bin"), &[id]).unwrap())
        .collect();
    let mut native = NativeFrames::new(chunks, (0..3).map(|id| cell(id, 1)).collect(), 8).unwrap();
    native.sources.record(1, 0, 0);
    native.sources.record(2, 0, 1);
    native.sources.record(1, 1, 0);
    native.sources.record(3, 1, 2);
    assert_eq!(native.requests(&[1, 2, 3]).unwrap(), vec![0, 1, 2]);
    for id in 0..3 {
        native.accept(id, vec![id as u8]).unwrap();
    }
    native.retain_demand([1].into_iter()).unwrap();
    assert!(native.encoded[0].is_some());
    assert!(native.encoded[1].is_none());
    assert!(native.encoded[2].is_none());
}

#[wasm_bindgen_test]
fn a_pan_back_can_reuse_downloads_before_they_expire() {
    let chunks = (0..3)
        .map(|id| FrameChunk::from_bytes(format!("frames-{id}.bin"), &[id]).unwrap())
        .collect();
    let mut native = NativeFrames::new(chunks, (0..3).map(|id| cell(id, 1)).collect(), 8).unwrap();
    assert_eq!(native.requests(&[1, 2, 3]).unwrap(), vec![0, 1, 2]);
    for id in 0..3 {
        native.accept(id, vec![id as u8]).unwrap();
    }
    native.retain_at([1, 2].into_iter(), 100.0).unwrap();
    assert!(
        native.encoded[2].is_none(),
        "late response for an abandoned view"
    );
    native.retain_at([2].into_iter(), 200.0).unwrap();
    native.retain_at([1].into_iter(), 3200.0).unwrap();
    assert!(native.requests(&[1]).unwrap().is_empty());
    // A survey can precede a change of direction by several seconds.
    for now in [7400.0, 15_000.0, 23_199.0] {
        native.retain_at([1].into_iter(), now).unwrap();
        assert_eq!(native.cached_bytes(), 2);
        assert!(native.requests(&[1, 2]).unwrap().is_empty());
    }
    native.retain_at([1].into_iter(), 23_200.0).unwrap();
    assert_eq!(native.cached_bytes(), 1);
    assert_eq!(native.requests(&[1, 2]).unwrap(), vec![1]);
    native.suspend();
    assert_eq!(native.cached_bytes(), 0);
}

#[wasm_bindgen_test]
fn a_ground_sheet_takes_the_mean_of_the_pixels_that_show() {
    let rgba = [10, 20, 30, 255, 30, 40, 50, 255, 200, 200, 200, 0];
    assert_eq!(colours::mean(&rgba), [20, 30, 40]);
}
