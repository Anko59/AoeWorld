use super::*;

#[wasm_bindgen_test]
fn a_cold_collapse_cannot_borrow_pixels_from_a_later_phase() {
    let mut art = art();
    let part = animation(&mut art);
    art.compositions[0].states = vec![(0, vec![part])];
    let mut building = unit(SceneUnitKind::TownCenter);
    building.visual.set_moving(true);
    art.resident.swap(0, 1);
    assert!(art.resident[0].is_none());
    assert!(art.resident[1].is_some());
    assert!(
        world_sprite_frames(&art, &[], &[], &[building], camera(), 0)
            .iter()
            .all(|(_, _, _, id)| *id != u64::from(building.id.0))
    );
    assert_eq!(
        crate::scene_native_substitutes(&art, &[building], &[], camera(), 0),
        [(1, 0, false)]
    );
}

fn animation(art: &mut GameArt) -> crate::BuildingPart {
    let mut part = art.compositions[0].parts[0].clone();
    let mut first = part.frame;
    first.stream = 1;
    first.size = [100.0, 80.0];
    first.anchor = [50.0, 80.0];
    part.frame = first;
    part.animation = vec![
        first,
        GameFrame {
            stream: 2,
            size: [90.0, 70.0],
            anchor: [45.0, 75.0],
            ..first
        },
    ];
    part.angles = 1;
    part.frame_rate = 0.05;
    part.replay_delay = 0.0;
    part.offset = [-7.0, 11.0];
    art.resident = vec![
        Some(crate::AtlasAddress {
            page: 8,
            uv: [0.1, 0.2, 0.04, 0.03],
        }),
        None,
    ];
    part
}

#[wasm_bindgen_test]
fn cold_native_building_parts_keep_their_own_previous_geometry_and_dat_offset() {
    let mut art = art();
    let part = animation(&mut art);
    art.compositions[0].parts = vec![part];
    let u = unit(SceneUnitKind::TownCenter);
    let before = world_sprite_frames(&art, &[], &[], &[u], camera(), 0);
    assert_eq!(before.len(), 1);
    assert_eq!(crate::scene_native_frames(&art, &[u], camera(), 50), [2]);
    let after = world_sprite_frames(&art, &[], &[], &[u], camera(), 50);
    assert_eq!(after.len(), 1, "cold building layers must remain visible");
    assert_eq!(after[0].0.uv, before[0].0.uv);
    assert_eq!(after[0].0.position, before[0].0.position);
    assert_eq!(after[0].1.size, before[0].1.size);
    assert_eq!(after[0].1.anchor, before[0].1.anchor);
}

#[wasm_bindgen_test]
fn cold_native_environment_parts_keep_their_own_previous_geometry_and_dat_offset() {
    let mut art = art();
    let part = animation(&mut art);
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
    let r = SceneResource {
        id: 0, // Starts with the page clock.
        position: [0.5; 2],
        elevation_meters: 0.0,
        kind: 1,
        visual_family: 0,
        visual_variant: 0,
        highlight: 0,
    };
    // The tree body and its cast shadow texels on the ground.
    let before = world_sprite_frames(&art, &[], &[r], &[], camera(), 0);
    assert_eq!(before.len(), 2);
    assert_eq!(
        crate::scene_resource_native_frames(&art, &[r], camera(), 51),
        [2]
    );
    let after = world_sprite_frames(&art, &[], &[r], &[], camera(), 51);
    assert_eq!(
        after.len(),
        2,
        "cold environment layers must remain visible"
    );
    assert_eq!(
        before
            .iter()
            .filter(|(sprite, ..)| sprite.is_ground())
            .count(),
        1
    );
    for (prior, current) in before.iter().zip(&after) {
        assert_eq!(current.0.pages, prior.0.pages);
        assert_eq!(current.0.uv, prior.0.uv);
        assert_eq!(current.0.position, prior.0.position);
        assert_eq!(current.1.size, prior.1.size);
        assert_eq!(current.1.anchor, prior.1.anchor);
    }
}

#[wasm_bindgen_test]
fn native_substitutions_keep_raw_demand_and_pin_only_visible_resident_representations() {
    let mut art = art();
    let part = animation(&mut art);
    art.compositions[0].parts = vec![part];
    let building = unit(SceneUnitKind::TownCenter);
    assert_eq!(
        crate::scene_native_substitutes(&art, &[building], &[], camera(), 51),
        [(2, 1, true)]
    );
    assert_eq!(
        crate::scene_native_frames(&art, &[building], camera(), 51),
        [2]
    );
    art.resident[0] = None;
    assert_eq!(
        crate::scene_native_substitutes(&art, &[building], &[], camera(), 51),
        [(2, 0, true)]
    );
    let distant = SceneUnit {
        position: [10000.0; 2],
        ..building
    };
    assert!(crate::scene_native_substitutes(&art, &[distant], &[], camera(), 51).is_empty());
}

#[wasm_bindgen_test]
fn streamed_rally_flags_request_native_pixels_and_hold_the_previous_phase() {
    let mut art = art();
    let part = animation(&mut art);
    art.scenery.rally_flags = vec![part.animation[1]; 10];
    art.scenery.rally_flags[0] = part.animation[0];
    let flag = SceneResource {
        id: 55,
        position: [0.5; 2],
        elevation_meters: 0.0,
        kind: SceneResource::RALLY_FLAG,
        visual_family: 0,
        visual_variant: 1,
        highlight: 0,
    };
    assert_eq!(
        crate::scene_resource_native_frames(&art, &[flag], camera(), 0),
        [2]
    );
    assert_eq!(
        crate::scene_native_substitutes(&art, &[], &[flag], camera(), 0),
        [(2, 1, true)]
    );
    let shown = world_sprite_frames(&art, &[], &[flag], &[], camera(), 0);
    let body = shown
        .iter()
        .find(|(sprite, _, _, _)| sprite.color[3] == 1.0)
        .unwrap();
    assert_eq!(body.1.stream, 1);
    assert_eq!(body.1.atlas, art.resident[0].unwrap());
}

#[wasm_bindgen_test]
fn cold_building_click_uses_displayed_alpha() {
    let mut art = art();
    let part = animation(&mut art);
    art.compositions[0].parts = vec![part];
    let texel = 1.0 / crate::GAME_ATLAS_SIDE as f32;
    art.resident[0].as_mut().unwrap().uv = [0., 0., texel, texel];
    let u = unit(SceneUnitKind::TownCenter);
    let sprite = world_sprite_frames(&art, &[], &[], &[u], camera(), 50)[0].0;
    let point = aoe_core::ScreenPoint {
        x: (1. + f64::from(sprite.position[0])) * camera().viewport[0] / 2.,
        y: (1. - f64::from(sprite.position[1])) * camera().viewport[1] / 2.,
    };
    for alpha in [255, 0] {
        art.pick_masks
            .note_tile([8, 0, 0, 1, 1], &[alpha; 4], 1, [0; 2]);
        assert_eq!(
            crate::game_renderer::drawn(&art, u, camera(), 50)
                .parts(0)
                .iter()
                .any(|part| part.building_hit(u, point)),
            alpha != 0
        );
    }
}

#[wasm_bindgen_test]
fn collapse_streams_the_displayed_pose_and_looks_ahead_only_to_rubble() {
    let mut art = art();
    let mut part = animation(&mut art);
    let mut ruin = part.clone();
    ruin.animation.clear();
    ruin.frame.stream = 5;
    part.frame_rate = 0.1;
    part.animation = (1..=4)
        .map(|stream| GameFrame {
            stream,
            ..part.frame
        })
        .collect();
    art.compositions[0].states = vec![(0, vec![part]), (1, vec![ruin])];
    let mut building = unit(SceneUnitKind::TownCenter);
    building.visual.set_moving(true);
    for (elapsed, current, future) in [(1.0, 1, vec![]), (211.0, 3, vec![5]), (420.0, 5, vec![])] {
        art.building_clocks = vec![(building.id.0, elapsed)];
        assert_eq!(
            crate::scene_native_prefetch(&art, &[building], camera(), 0),
            (vec![current], future)
        );
    }
}

#[wasm_bindgen_test]
fn imported_collapse_streams_only_the_current_pose() {
    let mut art = art();
    let slot = 600;
    art.actors.resize(slot + 1, Vec::new());
    art.actor_rows.resize(slot + 1, 1);
    let frame = art.village[1][0];
    art.actors[slot] = (1..=4)
        .map(|stream| GameFrame { stream, ..frame })
        .collect();
    let mut building = unit(SceneUnitKind::imported_actor(slot as u16, true, true).unwrap());
    building.visual.set_moving(true);
    for phase in 0..4 {
        let scene = [building.with_actor_frame(phase << 4)];
        assert_eq!(
            crate::scene_native_prefetch(&art, &scene, camera(), 0),
            (vec![u32::from(phase) + 1], vec![])
        );
    }
}

#[wasm_bindgen_test]
fn volley_demand_shares_visible_cells_without_losing_a_different_pitch() {
    let mut art = art();
    let frame = art.village[1][0];
    art.actors = vec![
        (1..=480)
            .map(|stream| GameFrame { stream, ..frame })
            .collect(),
    ];
    let mut shot = unit(SceneUnitKind::actor(0)).with_actor_frame(0);
    shot.visual = shot.visual.with_plain_arrow();
    let mut outside = shot;
    outside.position = [9000.0; 2];
    let other = shot.with_actor_frame(1 << 4);
    let volley = [outside, shot, shot, other];
    let cells = crate::scene_native_substitutes(&art, &volley, &[], camera(), 0);
    assert_eq!(cells.iter().map(|c| c.0).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(
        crate::scene_native_prefetch(&art, &volley, camera(), 0),
        (vec![1, 2], vec![3, 4])
    );
}
