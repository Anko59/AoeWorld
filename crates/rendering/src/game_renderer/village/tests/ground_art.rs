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

/// World depth of a ground quad at a screen row, as the shaders interpolate it.
pub(super) fn ground_depth((sprite, key): (Sprite, f64), row: f64) -> f64 {
    let viewport = camera().viewport[1];
    let center = (1.0 - f64::from(sprite.position[1])) * viewport / 2.0;
    let half = f64::from(sprite.radius[1]) * viewport / 2.0;
    let t = ((row - center + half) / (2.0 * half)).clamp(0.0, 1.0);
    let [top, bottom, ..] = sprite.depths.map(f64::from);
    key + top + (bottom - top) * t
}

#[wasm_bindgen_test]
fn a_corpse_lies_under_an_actor_standing_just_behind_it() {
    let art = art_with_archers();
    let corpse = actor(SceneUnitKind::ArcherDie, 20, [10.5, 10.5]);
    let standing = actor(SceneUnitKind::ArcherStand, 21, [10.3, 10.3]);
    let frames =
        super::super::world_sprite_frames(&art, &[], &[], &[corpse, standing], camera(), 0);
    assert!(depths(&frames, 20).is_empty(), "a corpse never stands");
    let lying = ground(&frames, 20);
    let upright = depths(&frames, 21);
    assert!(!lying.is_empty() && !upright.is_empty());
    let projection = aoe_core::Camera::new(camera().center, camera().viewport);
    let feet = projection
        .world_to_screen_at_height(standing.position, 0.0)
        .y;
    // Every row of the standing body, down to its feet, wins over the corpse.
    for part in lying {
        for row in [feet - 60.0, feet - 20.0, feet] {
            let corpse = ground_depth(part, row);
            assert!(
                upright.iter().all(|d| *d > corpse),
                "{corpse} hides {upright:?}"
            );
        }
        // Still above the flat ground it lies on.
        assert!(ground_depth(part, feet) > surface_depth([10.3, 10.3, 0.0]));
    }
}

#[wasm_bindgen_test]
fn a_tree_shadow_lies_under_a_woodcutter_beside_the_trunk() {
    let mut art = art_with_archers();
    // A native (DE) tree: its frame carries the shadow texels beside the trunk.
    let part = art.compositions[0].parts[0].clone();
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
    assert!(
        trunk
            .iter()
            .any(|f| f.0.pages[3] & Sprite::BODY_TEXELS != 0)
    );
    let shadow = ground(&frames, 100);
    let upright = depths(&frames, 11);
    assert!(!shadow.is_empty() && !upright.is_empty());
    let projection = aoe_core::Camera::new(camera().center, camera().viewport);
    let feet = projection.world_to_screen_at_height(cutter.position, 0.0).y;
    for part in shadow {
        assert!(part.0.pages[3] & Sprite::SHADOW_TEXELS != 0 || part.0.color[3] < 1.0);
        assert!(upright.iter().all(|d| *d > ground_depth(part, feet)));
    }
}
