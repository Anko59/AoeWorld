use super::*;

#[wasm_bindgen_test]
fn review_cold_actor_picks_resident_phase() {
    let mut art = art();
    let unit = SceneUnit {
        kind: Default::default(),
        id: EntityId(7),
        position: [10.5; 2],
        visual: crate::SceneUnitVisual::new(true),
        facing: 16,
        elevation_meters: 0.,
    };
    let mut warm = frame([40., 77.], [23., 60.]);
    warm.stream = 1;
    let cold = GameFrame {
        stream: 2,
        size: [30., 70.],
        ..warm
    };
    art.actors[unit.kind.actor_slot().unwrap()] = [warm, cold].repeat(16);
    art.resident = vec![Some(warm.atlas), None];
    art.pick_masks
        .note_tile([0, 512, 512, 20, 20], &[0; 1600], 20, [0, 0]);
    let camera = camera(1.);
    let drawn = world_sprite_frames(&art, &ground(), &[], &[unit], camera, 0);
    let bounds = rect(&drawn.last().unwrap().0);
    let picks = crate::game_renderer::drawn(&art, unit, camera, 0);
    let body = &picks.parts(0)[0];
    assert_eq!((body.frame_index, body.phase, body.stream), (0, 0, 1));
    assert_eq!(body.atlas(), warm.atlas);
    assert!(!body.hit(aoe_core::ScreenPoint {
        x: bounds[0] + 2.,
        y: bounds[1] + 2.
    }));
    near(body.bounds, bounds);
}

#[wasm_bindgen_test]
fn review_shore_fish_picks_displayed_phase() {
    let mut art = art();
    let fish = SceneResource {
        visual_family: 5,
        id: 2,
        ..resource(0)
    };
    let clear = frame([80., 100.], [40., 90.]);
    let mut solid = clear;
    solid.atlas.page = 1;
    art.fishing[0] = vec![solid, clear];
    art.pick_masks
        .note_tile([0, 512, 512, 20, 20], &[0; 1600], 20, [0, 0]);
    art.pick_masks
        .note_tile([1, 512, 512, 20, 20], &[255; 1600], 20, [0, 0]);
    let camera = camera(1.);
    for dat in [false, true] {
        if dat {
            art.environment.push(crate::BuildingArt {
                unit_id: 69,
                footprint: [1.; 2],
                foundation_material: None,
                parts: vec![crate::BuildingPart {
                    frame: solid,
                    animation: vec![solid, clear],
                    angles: 1,
                    frame_rate: 0.25,
                    replay_delay: 0.,
                    offset: [0.; 2],
                    depth: 0.,
                }],
                states: vec![],
                construction: vec![],
                damage: vec![],
            });
        }
        let drawn = world_sprite_frames(&art, &ground(), &[fish], &[], camera, 300);
        assert_eq!(drawn.last().unwrap().1.atlas, clear.atlas);
        let point = aoe_core::ScreenPoint { x: 256., y: 200. };
        assert!(
            crate::scene_resource_pick(&art, fish, camera, 0, point)
                .unwrap()
                .1
        );
        assert!(
            !crate::scene_resource_pick(&art, fish, camera, 300, point)
                .unwrap()
                .1
        );
    }
}
