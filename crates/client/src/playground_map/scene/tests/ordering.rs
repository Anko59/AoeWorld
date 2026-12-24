use super::review_tests::{client, contact_scene};
use super::*;
use aoe_core::TileRect;
use aoe_core::{EntityId, PlayerId};
use aoe_protocol::{Age, BuildingKind, ConstructionState, GameplayBuildingState};
use wasm_bindgen_test::wasm_bindgen_test;

fn building(id: u32) -> GameplayBuildingState {
    GameplayBuildingState {
        id: EntityId(id),
        player: PlayerId(1),
        age: Age::Dark,
        kind: BuildingKind::House,
        footprint: TileRect::from_xywh(282, 603, 2, 2),
        construction: ConstructionState::Complete,
        progress_permille: 1000,
        hp: 550,
        max_hp: 550,
        los: 4,
        food_remaining: None,

        production_queue: Vec::new(),
        last_hit: None,
        flags: Default::default(),
        rally_point: None,
        farm_reseeds: 0,
        upkeep: None,
        garrison: Vec::new(),
        bridge_span: None,
    }
}

#[wasm_bindgen_test]
async fn dense_scene_keeps_canonical_ids_across_shuffled_buildings_and_rubble() {
    let scene = contact_scene();
    let mut client = client(&scene).await;
    // Authoritative unit 1 sorts between the low building and the shuffled tail.
    client.village.buildings = (2..8192).rev().chain([0]).map(building).collect();
    client.village.rubble = vec![(building(8193), 0..u64::MAX), (building(8192), 0..u64::MAX)];
    let result = units(&client, &scene);
    assert_eq!(result.len(), 8194);
    for (id, unit) in result.iter().enumerate() {
        assert_eq!(unit.id, EntityId(id as u32));
        assert!(unit.elevation_meters.is_finite());
    }
    client.canvas.remove();
}

#[wasm_bindgen_test]
fn interleaved_bridge_keeps_piece_order_in_the_sorted_scene() {
    // Bridge pieces share their building's ID; emission needs native bridge
    // art, so the ordering step is exercised directly on emitted pieces.
    let actor = |id: u32, x: f64| aoe_rendering::SceneUnit {
        kind: aoe_rendering::SceneUnitKind::building(9),
        id: EntityId(id),
        position: [x, 603.5],
        visual: aoe_rendering::SceneUnitVisual::new(false),
        facing: 0,
        elevation_meters: 0.0,
    };
    for extra in [0, 64] {
        let mut units = vec![actor(4, 0.0)];
        units.extend((0..4).map(|offset| actor(2, 281.5 + offset as f64)));
        units.extend((0..extra).map(|offset| actor(u32::MAX - 257 * offset, 0.0)));
        units.push(actor(0, 0.0));
        super::unit_scene::order(&mut units);
        assert!(units.windows(2).all(|pair| pair[0].id <= pair[1].id));
        let pieces: Vec<_> = units.iter().filter(|u| u.id == EntityId(2)).collect();
        assert_eq!(pieces.len(), 4);
        for (offset, piece) in pieces.iter().enumerate() {
            assert_eq!(piece.position, [281.5 + offset as f64, 603.5]);
        }
        assert_eq!(units[0].id, EntityId(0));
        assert_eq!(
            units.last().unwrap().id,
            EntityId(if extra == 0 { 4 } else { u32::MAX })
        );
    }
}

#[wasm_bindgen_test]
async fn prepared_actor_culling_keeps_the_authoritative_and_selected_offscreen_units() {
    let mut scene = contact_scene();
    let mut client = client(&scene).await;
    let mut distant = *client.units.values().next().unwrap();
    distant.id = EntityId(9000);
    distant.position = aoe_core::WorldPosition::new(1000 * aoe_core::FIXED_SUBUNITS_PER_TILE, 0);
    client.units.insert(distant.id, distant);
    client.selected.units.push(distant.id);
    let mut far_building = building(3);
    far_building.footprint = TileRect::from_xywh(1000, 0, 2, 2);
    client.village.buildings = vec![building(2), far_building];
    scene.actor_extents = Some(client.art.scene_actor_extents());
    let result = units(&client, &scene);
    assert_eq!(
        result.iter().map(|u| u.id).collect::<Vec<_>>(),
        [EntityId(1), EntityId(2)]
    );
    assert!(client.units.contains_key(&distant.id));
    assert!(client.selected.units.contains(&distant.id));
    assert_eq!(client.village.buildings.len(), 2);
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn a_pose_at_the_edge_keeps_the_widest_and_tallest_frames_in_its_row() {
    let mut scene = contact_scene();
    let mut client = client(&scene).await;
    let scout = units(&client, &scene)[0];
    let row = scout.kind.actor_slot().unwrap();
    let frame = |size, anchor| aoe_rendering::GameFrame {
        stream: 0,
        atlas: aoe_rendering::AtlasAddress::WHITE,
        size,
        anchor,
    };
    client.art.actors.resize(row + 2, Vec::new());
    client.art.actors[row] = vec![
        frame([24.0; 2], [12.0; 2]),
        frame([112.0, 24.0], [10.0, 12.0]),
        frame([24.0, 110.0], [12.0, 102.0]),
    ];
    let rows = client.art.pose_extents();
    // Different frames reach 102 native pixels right and up. At 128/96
    // scale that is 136 pixels, plus eight for the shadow margin.
    assert_eq!(rows[row], [144.0; 2]);
    assert_eq!(rows[row + 1], [64.0; 2]);
    let broad = client.art.scene_actor_extents();
    scene.actor_extents = Some(broad);
    client.scene_actor_extents = Some((broad, rows));

    // The origin is 128 pixels left of the screen. The second frame
    // still reaches eight pixels into view.
    client.camera.center[0] += 3.0;
    client.camera.center[1] -= 3.0;
    assert_eq!(client.camera.world_to_screen(scout.position).x, -128.0);
    assert_eq!(units(&client, &scene)[0].id, scout.id);
    // Still inside the broad scene bound, now outside this pose.
    client.camera.center[0] += 0.25;
    client.camera.center[1] -= 0.25;
    assert!(units(&client, &scene).is_empty());
    client.scene_actor_extents = None;
    assert_eq!(units(&client, &scene)[0].id, scout.id);
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn leading_edge_gathers_art_without_adding_draw_or_pick_targets() {
    let mut scene = contact_scene();
    let mut client = client(&scene).await;
    let mut approaching = *client.units.values().next().unwrap();
    approaching.id = EntityId(9001);
    approaching.position =
        aoe_core::WorldPosition::new(1000 * aoe_core::FIXED_SUBUNITS_PER_TILE, 0);
    client.units.insert(approaching.id, approaching);
    let mut distant = building(9002);
    distant.footprint = TileRect::from_xywh(1000, 0, 2, 2);
    client.village.buildings = vec![building(2), distant];
    scene.actor_extents = Some(client.art.scene_actor_extents());
    let current = units(&client, &scene);
    let (painted, ahead) = unit_scene::gather(&client, &scene, Some([1000.0, 0.0]));
    assert!(painted == current);
    assert_eq!(
        painted.iter().map(|u| u.id).collect::<Vec<_>>(),
        [EntityId(1), EntityId(2)]
    );
    assert_eq!(
        ahead.iter().map(|u| u.id).collect::<Vec<_>>(),
        [EntityId(9001), EntityId(9002)]
    );
    assert!(unit_scene::gather(&client, &scene, None).1.is_empty());
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn rubble_age_uses_the_removal_tick_even_for_different_art_durations() {
    let mut client = client(&contact_scene()).await;
    client.village.rubble = vec![
        (building(7), 12..100),
        (building(9), 12..80),
        (building(5), 14..90),
    ];
    let clocks = client
        .village
        .destruction_times(13.5, 10)
        .collect::<Vec<_>>();
    assert_eq!(clocks, [(7, 150.0), (9, 150.0), (5, 0.0)]);
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn crowded_selection_preserves_click_order_and_only_marks_living_members() {
    let scene = contact_scene();
    let mut client = client(&scene).await;
    let template = client.units[&EntityId(1)];
    for n in 2..=1024 {
        let mut unit = template;
        unit.id = EntityId(n);
        if n == 7 {
            unit.hp = 0;
        }
        client.units.insert(unit.id, unit);
    }
    let mut ids = (1..=1025).step_by(2).map(EntityId).collect::<Vec<_>>();
    for _ in 0..2 {
        client.selected.units(ids.clone());
        let shown = units(&client, &scene);
        let selected = shown
            .iter()
            .filter(|actor| actor.visual.selected())
            .map(|actor| actor.id)
            .collect::<Vec<_>>();
        let expected = (1..=1024)
            .step_by(2)
            .filter(|&n| n != 7)
            .map(EntityId)
            .collect::<Vec<_>>();
        assert_eq!(selected, expected);
        assert_eq!(client.selected.units, ids);
        ids.reverse();
    }
    client.canvas.remove();
}
