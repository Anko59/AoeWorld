use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn thumbnail_uses_native_owner_weights_and_preserves_unmasked_art_and_shadows() {
    let colour = [12, 30, 220, 255, 80, 90, 100, 255, 0, 0, 0, 0];
    let mask = [0, 0, 0, 0, 7, 0, 0, 128, 0, 0, 0, 0];
    let shadow = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 70];
    let bytes = compressed::encode_frame([3, 1], [&colour, &mask, &shadow]).unwrap();
    let pixels = strategic_frame(&bytes, 3, 1, 0x4191f5).unwrap();
    assert_eq!(&pixels[..4], &colour[..4]);
    assert_eq!(
        &pixels[4..8],
        &aoe_assets::pack::blend_player([80, 90, 100, 255], 7, 128, [65, 145, 245])
    );
    assert_eq!(&pixels[8..], &shadow[8..]);
}

#[wasm_bindgen_test]
fn thumbnails_keep_resolved_pages_chunk_offsets_anchors_and_part_geometry() {
    let mut value = manifest::fixture();
    value["pages"][0]["color"] = "buildings/color.png".into();
    value["chunks"] =
        serde_json::json!([{"file":"buildings/de.bin","hash":"a".repeat(64),"bytes":64}]);
    let mut frame = value["frames"][0].clone();
    frame["native"] = serde_json::json!({"chunk":0,"offset":8,"length":16});
    value["frames"].as_array_mut().unwrap().push(frame);
    let mut manifest: Manifest = serde_json::from_value(value).unwrap();
    let part = |record| manifest::BuildingPart {
        record,
        frames: 1,
        angles: 1,
        primary: true,
        frame_rate: 0.0,
        replay_delay: 0.0,
        offset: [3, 5],
        misplacement: [1.0, -0.5],
    };
    manifest.buildings.push(manifest::BuildingComposition {
        unit_id: 109,
        footprint: [3.0; 2],
        foundation_slp: None,
        foundation_size: [0; 2],
        parts: vec![part(Some(0)), part(None), part(Some(1))],
        construction: vec![],
        states: vec![],
        damage: vec![],
    });
    let recipes = thumbnails(&manifest, None).unwrap();
    let parts = js_sys::JSON::stringify(&recipes.get(&109.into()))
        .unwrap()
        .as_string()
        .unwrap();
    let parts: serde_json::Value = serde_json::from_str(&parts).unwrap();
    assert_eq!(parts.as_array().unwrap().len(), 2);
    assert_eq!(
        parts[0],
        serde_json::json!({"dx":27,"dy":-31,"scale":1,"frame":{
            "images":["buildings/color.png","player.png"],"x":0,"y":0,"width":2,"height":4,"anchor_x":1,"anchor_y":2
        }})
    );
    assert_eq!(
        parts[1]["frame"]["bytes"],
        serde_json::json!(["buildings/de.bin", 8, 16])
    );
}

#[wasm_bindgen_test]
fn civilisation_thumbnails_share_the_first_standing_frame_and_its_scale() {
    use aoe_assets::catalog::civilisations::{BuildingArt, NativeAnimation};

    let mut value = manifest::fixture();
    value["chunks"] = serde_json::json!([
        {"file":"civilisations/frames-0000.bin","hash":"a".repeat(64),"bytes":64}
    ]);
    let mut frame = value["frames"][0].clone();
    frame["source"] = "civ/31".into();
    frame["native"] = serde_json::json!({"chunk":0,"offset":8,"length":16});
    value["frames"].as_array_mut().unwrap().push(frame);
    let manifest: Manifest = serde_json::from_value(value).unwrap();
    let art = CivilisationArt {
        animations: vec![NativeAnimation {
            id: 31,
            frames: 1,
            source_frames: 1,
            rows: 1,
            scale: 2,
            frame_seconds: 0.0,
            replay_seconds: 0.0,
        }],
        buildings: [6, 28]
            .map(|civ| BuildingArt {
                civ,
                id: 109,
                idle: Some(0),
                open: None,
                construction: None,
                death: None,
                garrison: None,
                rubble: None,
                damaged: Vec::new(),
            })
            .into(),
        ..Default::default()
    };
    let recipes = thumbnails(&manifest, Some(&art)).unwrap();
    assert_eq!(recipes.size(), 1);
    let parts = js_sys::JSON::stringify(&recipes.get(&civilisation_thumbnail_key(0).into()))
        .unwrap()
        .as_string()
        .unwrap();
    let parts: serde_json::Value = serde_json::from_str(&parts).unwrap();
    assert_eq!(
        parts,
        serde_json::json!([{"dx":0,"dy":0,"scale":2,"frame":{
            "bytes":["civilisations/frames-0000.bin",8,16],"x":0,"y":0,"width":2,"height":4,
            "anchor_x":1,"anchor_y":2
        }}])
    );
}
