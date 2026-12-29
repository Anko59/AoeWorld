use super::*;
use crate::pack::{AtlasPage, FrameRecord};

#[test]
fn interface_catalog_uses_exact_frames_and_rejects_incomplete_sheets() {
    let hash = "a".repeat(64);
    let mut manifest = Manifest {
        animals: Vec::new(),
        terrains: Vec::new(),
        chunks: Vec::new(),
        version: 1,
        converter: "synthetic".into(),
        input_hash: hash.clone(),
        pages: vec![AtlasPage {
            color: "color-000.png".into(),
            color_hash: hash.clone(),
            player: "p.png".into(),
            player_hash: hash.clone(),
            shadow: "s.png".into(),
            shadow_hash: hash.clone(),
            outline: "o.png".into(),
            outline_hash: hash.clone(),
            width: 2048,
            height: 2048,
        }],
        frames: vec![],
        buildings: vec![],
        building_data: String::new(),
    };
    assert!(art(&manifest, 50730, 11).unwrap().is_none());
    manifest.frames.push(FrameRecord {
        native: None,
        source: "interfac.drs:[32, 112, 108, 115]:50730".into(),
        source_hash: hash,
        frame: 11,
        page: 0,
        x: 70,
        y: 90,
        width: 36,
        height: 36,
        anchor_x: 0,
        anchor_y: 0,
    });
    let selected = art(&manifest, 50730, 11).unwrap().unwrap();
    assert_eq!((selected.x, selected.y, selected.width), (70, 90, 36));
    assert_eq!(selected.page, "color-000.png");
    assert!(art(&manifest, 50730, 12).is_err());
    assert!(crop(selected.clone(), 35, 0, 2, 2).is_err());
    let cropped = crop(selected, 1, 2, 24, 19).unwrap();
    assert_eq!(
        (cropped.x, cropped.y, cropped.width, cropped.height),
        (71, 92, 24, 19)
    );
}
