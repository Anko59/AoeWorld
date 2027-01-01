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
fn flat_ground_plants_lie_below_a_unit_behind_them_but_bushes_y_sort() {
    // Owner feedback: flat ground decor (moss, grass tufts, flowers) must
    // never hide a unit walking over it, so it draws on the ground plane
    // below every unit and building. Only tall decor (bushes) y-sorts.
    let mut art = art_with_archers();
    let make_part = |page: u32| {
        let mut part = art.compositions[0].parts[0].clone();
        part.frame = GameFrame {
            stream: 0,
            atlas: crate::AtlasAddress {
                page,
                uv: [0.0, 0.0, 0.02, 0.02],
            },
            size: [32.0, 16.0],
            anchor: [16.0, 16.0],
        };
        part
    };
    // DE 1358 Grass Green (flat family 1) and 1360 Plant Bush Green (family 7).
    for (unit_id, page) in [(1358, 8), (1360, 9), (1353, 10), (1352, 11)] {
        let part = make_part(page);
        art.environment.push(crate::BuildingArt {
            unit_id,
            footprint: [1.0; 2],
            foundation_material: None,
            parts: vec![part],
            construction: Vec::new(),
            states: Vec::new(),
            damage: Vec::new(),
        });
    }
    let plant = |id: u64, family: u8| SceneResource {
        position: [10.7, 10.7],
        id,
        kind: SceneResource::PLANT,
        visual_variant: 0,
        visual_family: family,
        elevation_meters: 0.0,
        highlight: 0,
    };
    let grass = plant(100, 1);
    let bush = plant(101, 7);
    let unit = actor(SceneUnitKind::ArcherStand, 11, [10.4, 10.4]);
    let plants = [grass, bush, plant(102, 12), plant(103, 13)];
    let frames = world_sprite_frames(&art, &[], &plants, &[unit], camera(), 0);
    let grass_frames: Vec<_> = frames.iter().filter(|f| f.3 == 100).collect();
    assert!(!grass_frames.is_empty(), "flat grass is drawn");
    assert!(
        grass_frames.iter().all(|f| f.0.is_ground()),
        "flat grass lies on the ground plane"
    );
    let bush_frames: Vec<_> = frames.iter().filter(|f| f.3 == 101).collect();
    assert!(!bush_frames.is_empty(), "bush is drawn");
    assert!(
        bush_frames.iter().all(|f| !f.0.is_ground()),
        "a tall bush y-sorts with upright bodies"
    );
    let layers = crate::game_renderer::world_layers::direct_world_layers(
        [],
        &art,
        &[],
        &plants,
        &[unit],
        camera(),
        0,
    );
    let order: Vec<u64> = layers
        .iter()
        .filter_map(|layer| match layer {
            WorldLayer::Sprite(_, _, _, id) => Some(*id),
            _ => None,
        })
        .collect();
    // The unit's cast shadow is an early ground entry; its body is its last.
    let body_of = |id: u64| order.iter().rposition(|&x| x == id).expect("drawn");
    assert!(
        order.iter().position(|&x| x == 100).expect("grass drawn") < body_of(11),
        "grass in front of the unit still draws below its body: {order:?}"
    );
    for id in [102, 103] {
        assert!(!ground(&frames, id).is_empty());
        assert!(body_of(id) < body_of(11));
    }
    assert!(
        body_of(101) > body_of(11),
        "bush in front of the unit y-sorts in front of it: {order:?}"
    );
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
        assert_eq!(part.color, [0.0, 0.0, 0.0, 3.5]);
        assert_ne!(part.pages[3] & Sprite::CAST_SHADOW, 0);
    }
}

#[wasm_bindgen_test]
fn snow_on_the_near_bank_does_not_slice_through_a_summit() {
    let summit = SceneResource {
        position: [10.5; 2],
        id: 1,
        kind: SceneResource::MOUNTAIN,
        visual_variant: 0,
        visual_family: 0,
        elevation_meters: 4.0,
        highlight: 0,
    };
    let frame = GameFrame {
        stream: 0,
        atlas: crate::AtlasAddress::WHITE,
        size: [100.0; 2],
        anchor: [50.0; 2],
    };
    let depth = object_depth(WorldObject::Resource(summit, frame, None));
    assert!(depth > crate::ground_contact::depth([13.0; 2], 6.0));
    assert!(depth < crate::ground_contact::depth([14.0; 2], 6.0));
}
