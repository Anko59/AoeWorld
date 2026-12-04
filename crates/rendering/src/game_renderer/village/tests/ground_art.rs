//! Ground art (corpses, rubble, shadows) never covers a body standing on it.
use super::occlusion_tests::{actor, art_with_archers, camera, depths};
use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

pub(super) fn ground(frames: &[(Sprite, GameFrame, f64, u64)], id: u64) -> Vec<(Sprite, f64)> {
    frames
        .iter()
        .filter(|f| f.3 == id && f.0.pages[3] & Sprite::GROUND != 0)
        .map(|f| (f.0, f.2))
        .collect()
}

#[wasm_bindgen_test]
fn a_corpse_lies_under_an_actor_standing_just_behind_it() {
    let art = art_with_archers();
    let corpse = actor(SceneUnitKind::ArcherDie, 20, [10.5, 10.5]);
    let standing = actor(SceneUnitKind::ArcherStand, 21, [10.3, 10.3]);
    let frames =
        super::super::world_sprite_frames(&art, &[], &[], &[corpse, standing], camera(), 0);
    assert!(depths(&frames, 20).is_empty(), "a corpse never stands");
    assert!(!ground(&frames, 20).is_empty());
    assert!(!depths(&frames, 21).is_empty());
}

#[wasm_bindgen_test]
fn a_tree_shadow_lies_under_a_woodcutter_beside_the_trunk() {
    let mut art = art_with_archers();
    // A native (DE) tree: its frame carries the shadow texels beside the trunk.
    let mut part = art.compositions[0].parts[0].clone();
    part.frame.stream = 1;
    part.frame.atlas.page = 8;
    art.resident = vec![Some(part.frame.atlas)];
    art.set_resident_shadow(1, true);
    art.environment.push(crate::BuildingArt {
        unit_id: 349,
        footprint: [1.0; 2],
        foundation_material: None,
        parts: vec![part],
        construction: Vec::new(),
        states: Vec::new(),
        damage: Vec::new(),
    });
    let tree = SceneResource {
        position: [10.5; 2],
        id: 100,
        kind: 1,
        visual_variant: 0,
        visual_family: 0,
        elevation_meters: 0.0,
        highlight: 0,
    };
    // Beside the trunk and a little behind it: the trunk sorts in front.
    let cutter = actor(SceneUnitKind::ArcherStand, 11, [10.1, 10.7]);
    let frames = world_sprite_frames(&art, &[], &[tree], &[cutter], camera(), 0);
    let trunk: Vec<_> = frames.iter().filter(|f| f.3 == 100).collect();
    assert!(trunk.iter().any(|f| !f.0.is_ground() && f.0.pages[0] == 8));
    let shadow = ground(&frames, 100);
    assert!(!shadow.is_empty() && !depths(&frames, 11).is_empty());
    for (part, _) in shadow {
        assert_eq!(part.pages[0], 9);
        assert_eq!(part.color, [0.0, 0.0, 0.0, 1.0]);
        assert_ne!(part.pages[3] & Sprite::CAST_SHADOW, 0);
    }
}
