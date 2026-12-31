//! Pixel-accurate picking: transparent sprite corners must not intercept
//! clicks meant for whatever is behind them (or for the ground).
use super::*;
use aoe_rendering::AtlasAddress;

fn alpha_tile(width: u32, height: u32, opaque: impl Fn(u32, u32) -> bool) -> Vec<u8> {
    let mut tile = vec![0_u8; (width * height * 4) as usize];
    for row in 0..height {
        for col in 0..width {
            if opaque(col, row) {
                tile[((row * width + col) * 4 + 3) as usize] = 255;
            }
        }
    }
    tile
}

#[wasm_bindgen_test]
async fn transparent_building_corner_misses_and_opaque_centre_hits() {
    let mut client = fixture(1.0).await;
    // The Town Center body is a 200x160 frame at page 2, texel origin (0, 0);
    // only its centre block is opaque, like a roof over transparent sky.
    let frame = &mut client.art.compositions[0].parts[0].frame;
    frame.atlas = AtlasAddress {
        page: 2,
        uv: [0.0, 0.0, 200.0 / 2048.0, 160.0 / 2048.0],
    };
    let tile = alpha_tile(200, 160, |col, row| {
        (80..120).contains(&col) && (60..100).contains(&row)
    });
    client
        .art
        .pick_masks
        .note_tile([2, 0, 0, 200, 160], &tile, 200, [0, 0]);

    present(&mut client, 0);
    // Transparent corner with nothing behind it: the click reaches the ground.
    click(&mut client, [-80.0, -120.0]);
    assert_eq!(client.selected.building_id, None, "transparent corner");
    assert!(client.selected.units.is_empty(), "transparent corner");

    // Transparent corner over the scout behind the roof: the scout is hit.
    click(&mut client, [0.0, -130.0]);
    assert_eq!(client.selected.units, [EntityId(1)], "through the roof");
    assert_eq!(client.selected.building_id, None, "through the roof");

    // An opaque pixel of the same rectangle still selects the building.
    click(&mut client, [0.0, -80.0]);
    assert_eq!(
        client.selected.building_id,
        Some(EntityId(8)),
        "opaque centre"
    );
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn transparent_tree_corner_misses_and_opaque_trunk_hits() {
    let mut client = minimap_orders::recorded().await;
    let mut worker = client.units.remove(&EntityId(1)).unwrap();
    worker.kind = aoe_protocol::UnitKind::Villager;
    worker.player = owner(&client);
    worker.position = WorldPosition::from_tile_center(TileCoord::new(110, 110)).unwrap();
    client.units.insert(worker.id, worker);
    client.selected.units(vec![EntityId(1)]);
    client.village.buildings.clear();
    // The wood group is one 40x80 frame at page 2, texel origin (200, 0);
    // only the trunk strip and a small crown above the old ellipse are opaque.
    let mut frame = client.art.resources[0][0];
    frame.atlas = AtlasAddress {
        page: 2,
        uv: [200.0 / 2048.0, 0.0, 40.0 / 2048.0, 80.0 / 2048.0],
    };
    client.art.resources[1] = vec![frame];
    let tile = alpha_tile(40, 80, |col, row| {
        ((10..30).contains(&col) && (30..60).contains(&row)) || (col == 20 && row == 2)
    });
    client
        .art
        .pick_masks
        .note_tile([2, 200, 0, 40, 80], &tile, 40, [0, 0]);
    let tree = aoe_map::ResourceNode::starting(TileCoord::new(98, 98), aoe_map::ResourceKind::Wood)
        .unwrap();
    client.resources.apply(aoe_protocol::ResourceState {
        snapshot_page: None,
        subscription_revision: 1,
        from_revision: None,
        revision: 0,
        changes: vec![aoe_protocol::ResourceAmount {
            id: tree.id,
            remaining: tree.initial_amount,
        }],
    });
    client.fog.apply(aoe_protocol::FogState {
        revision: 1,
        tick: aoe_core::Tick(0),
        region: TileRect::from_xywh(0, 0, 1, 1),
        tiles: vec![],
        overview: vec![],
        disabled: true,
    });
    present(&mut client, 0);
    let (camera, scene) = client.rendered_frame.view().unwrap();
    let shown = client
        .rendered_frame
        .picking_resources(scene)
        .unwrap()
        .find(|r| r.id == tree.id)
        .unwrap();
    let projection = SceneCamera {
        center: camera.center,
        zoom: camera.zoom,
        viewport: camera.viewport,
        focus_elevation_meters: camera.focus_elevation_meters,
    };
    let [left, top, right, _] =
        aoe_rendering::resource_sprite_bounds(shown, frame, projection).unwrap();
    let crown = ScreenPoint {
        x: left + (right - left) * 20.5 / 40.0,
        y: top - 0.1,
    };
    assert_eq!(
        picking::resource(&client, crown),
        Some((tree.id, aoe_protocol::ResourceKind::Wood))
    );
    let beside = ScreenPoint { x: 628.0, y: 231.0 };
    assert_eq!(
        picking::resource(&client, beside),
        Some((tree.id, aoe_protocol::ResourceKind::Wood))
    );
    assert_eq!(picking::unit(&client, beside), None);
    orders::at_pointer(&mut client, beside, false);
    assert_eq!(
        minimap_orders::sent(&client),
        [Message::GatherSelectionOrder {
            sequence: 1,
            entity_ids: vec![EntityId(1)],
            resource_id: tree.id,
        }]
    );
    // Inside the tree hull ellipse but on a transparent texel left of the trunk.
    let corner = ScreenPoint {
        x: 640.0 - 19.0,
        y: 360.0 - 135.0,
    };
    assert_eq!(
        picking::resource(&client, corner),
        None,
        "transparent corner"
    );
    // On the opaque trunk.
    let trunk = ScreenPoint {
        x: 640.0,
        y: 360.0 - 129.0,
    };
    assert_eq!(
        picking::resource(&client, trunk),
        Some((tree.id, aoe_protocol::ResourceKind::Wood)),
        "opaque trunk"
    );
    client.canvas.remove();
}

fn cell(client: &mut Client, x: u32, opaque: bool) -> AtlasAddress {
    client
        .art
        .pick_masks
        .note_tile([2, x, 0, 8, 8], &alpha_tile(8, 8, |_, _| opaque), 8, [0, 0]);
    AtlasAddress {
        page: 2,
        uv: [x as f32 / 2048.0, 0.0, 8.0 / 2048.0, 8.0 / 2048.0],
    }
}

#[wasm_bindgen_test]
async fn presented_building_survives_skipped_animation_boundary() {
    let mut client = fixture(1.0).await;
    let a = cell(&mut client, 8, true);
    let b = cell(&mut client, 16, false);
    let part = &mut client.art.compositions[0].parts[0];
    part.frame_rate = 0.2;
    part.animation = vec![
        GameFrame {
            atlas: a,
            ..part.frame
        },
        GameFrame {
            atlas: b,
            ..part.frame
        },
    ];
    // Building 8 runs seven eighths of the 400 ms loop ahead: it turns at 250.
    present(&mut client, 249);
    client.last_frame = 250.0;
    click(&mut client, [60.0, -80.0]);
    assert_eq!(client.selected.building_id, Some(EntityId(8)));
    present(&mut client, 250);
    click(&mut client, [60.0, -80.0]);
    assert_eq!(client.selected.building_id, None);
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn presented_actor_keeps_fallback_through_upload_and_slot_reuse() {
    let mut client = fixture(1.0).await;
    let a = cell(&mut client, 8, true);
    let b = cell(&mut client, 16, false);
    let frame = client.art.standing[0];
    client.art.actors[crate::unit_visuals::Pose::ScoutStand as usize] = [
        GameFrame { stream: 2, ..frame },
        GameFrame { stream: 1, ..frame },
    ]
    .repeat(16);
    client.art.resident = vec![Some(a), None];
    present(&mut client, 0);
    let point = ScreenPoint { x: 640.0, y: 230.0 };
    assert_eq!(picking::unit(&client, point), Some(EntityId(1)));
    client.art.resident[1] = Some(b);
    client.rendered_frame.invalidate();
    assert_eq!(picking::unit(&client, point), Some(EntityId(1)));
    assert_eq!(client.rendered_frame.mask_bytes(&client.art.pick_masks), 16);
    cell(&mut client, 8, false);
    assert_eq!(client.rendered_frame.mask_bytes(&client.art.pick_masks), 24);
    assert_eq!(picking::unit(&client, point), Some(EntityId(1)));
    present(&mut client, 1);
    assert_eq!(client.rendered_frame.mask_bytes(&client.art.pick_masks), 16);
    assert_eq!(picking::unit(&client, point), None);
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn presented_masks_count_in_owned_memory() {
    use crate::playground::game::{fixture, memory};
    let client = std::rc::Rc::new(std::cell::RefCell::new(fixture(1.0).await));
    fixture::set_active(&client);
    cell(&mut client.borrow_mut(), 8, true);
    let snapshot: serde_json::Value =
        serde_json::from_str(&memory::client_memory_snapshot().unwrap()).unwrap();
    assert_eq!(snapshot["pick_mask_bytes"], 8);
    client.borrow().canvas.remove();
}

#[wasm_bindgen_test]
async fn presented_bar_bottom_limits_double_click() {
    let mut client = fixture(1.0).await;
    client.canvas.set_height(720);
    let bar = client.document.create_element("header").unwrap();
    bar.set_id("top-bar");
    client.document.body().unwrap().append_child(&bar).unwrap();
    client.camera.center = [103.5, 103.5];
    for (height, count) in [(36, 1), (56, 0)] {
        bar.set_attribute("style", &format!("position:fixed;top:0;height:{height}px"))
            .unwrap();
        picking::double_click(&mut client, EntityId(1));
        assert_eq!(client.selected.units.len(), count);
    }
    bar.remove();
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn presented_bar_bottom_limits_building_double_click() {
    let mut client = fixture(1.0).await;
    client.village.buildings[0].player = owner(&client);
    client.camera.center = [105.4, 105.4];
    client.art.compositions[0].parts.truncate(1);
    present(&mut client, 0);
    let bar = client.document.create_element("header").unwrap();
    bar.set_id("top-bar");
    client.document.body().unwrap().append_child(&bar).unwrap();
    for (height, count) in [(36, 1), (56, 0)] {
        bar.set_attribute("style", &format!("position:fixed;top:0;height:{height}px"))
            .unwrap();
        client.selected.building(EntityId(8));
        picking::double_building(&mut client);
        assert_eq!(client.selected.buildings.len(), count);
    }
    bar.remove();
    client.canvas.remove();
}

pub(in super::super) fn present(client: &mut Client, animation: usize) {
    client.canvas.set_width(client.camera.viewport[0] as u32);
    client.canvas.set_height(client.camera.viewport[1] as u32);
    let scene = prepare(client);
    let actors = units(client, &scene);
    let camera = SceneCamera {
        center: client.camera.center,
        zoom: client.camera.zoom,
        viewport: client.camera.viewport,
        focus_elevation_meters: client.camera.focus_elevation_meters,
    };
    let resources = crate::playground::game::map::scene_resources(client);
    assert!(
        crate::playground::game::map::render_cache::render_if_changed(
            client, &scene, &actors, &resources, camera, animation, false,
        )
        .unwrap()
    );
}

#[wasm_bindgen_test]
async fn farm_pick_after_skipped_pan_without_content_hash() {
    let mut client = fixture(1.0).await;
    assert!(client.map_content_hash.is_none());
    client.units.clear();
    client.camera.center = [88.5, 147.5];
    client.village.buildings[0].kind = BuildingKind::Farm;
    client.village.buildings[0].footprint = TileRect::from_xywh(87, 146, 3, 3);
    let tile = SceneTerrain {
        position: client.camera.center,
        material: 0,
        elevation_meters: 0.0,
        surface: aoe_rendering::SceneTerrainSurface::flat(0.0),
        appearance: None,
    };
    let scene = PreparedScene::new(client.camera, vec![tile]);
    let point = ScreenPoint { x: 640.0, y: 360.0 };
    let depth = aoe_rendering::surface_depth_at(&scene.triangles, point);
    assert_eq!(depth, Some(236.0));
    *client.terrain_scene.borrow_mut() = Some(std::rc::Rc::new(scene));
    present(&mut client, 0);

    // The renderer skips the pan. Both projections are inside the footprint.
    client.camera.center = [88.25, 147.25];
    click(&mut client, [0.0, 0.0]);
    assert_eq!(client.selected.building_id, Some(EntityId(8)));
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn scout_body_is_pickable_before_first_presentation() {
    let mut client = fixture(1.0).await;
    click(&mut client, [12.0, -130.0]);
    assert_eq!(client.selected.units, [EntityId(1)]);
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn building_is_pickable_after_empty_presentation() {
    let mut client = fixture(1.0).await;
    let buildings = client.village.buildings.clone();
    super::super::super::replace_buildings(&mut client, Vec::new());
    present(&mut client, 0);
    super::super::super::replace_buildings(&mut client, buildings);
    click(&mut client, [60.0, -80.0]);
    assert_eq!(client.selected.building_id, Some(EntityId(8)));
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn camera_link_picks_the_destination_before_its_first_draw() {
    use crate::playground::game::capture::Fragment;
    let mut client = fixture(1.0).await;
    present(&mut client, 0);
    // This pixel was the Town Center before the jump and is now the scout.
    Fragment([98.5, 98.5, 1.0, 0.0]).navigate(&mut client);
    click(&mut client, [0.0, -30.0]);
    assert_eq!(client.selected.units, [EntityId(1)]);
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn camera_link_discards_streamed_terrain_depth_before_first_draw() {
    use crate::playground::game::capture::Fragment;
    let mut client = fixture(1.0).await;
    client.map_content_hash = Some([1; 32]);
    client.camera.center = [110.5, 110.5];
    let tile = SceneTerrain {
        position: client.camera.center,
        material: 0,
        elevation_meters: 0.0,
        surface: aoe_rendering::SceneTerrainSurface::flat(0.0),
        appearance: None,
    };
    let scene = PreparedScene::new(client.camera, vec![tile]);
    let point = ScreenPoint { x: 640.0, y: 360.0 };
    assert_eq!(
        aoe_rendering::surface_depth_at(&scene.triangles, point),
        Some(221.0)
    );
    *client.terrain_scene.borrow_mut() = Some(std::rc::Rc::new(scene));
    present(&mut client, 0);

    Fragment([98.5, 98.5, 1.0, 0.0]).navigate(&mut client);
    click(&mut client, [0.0, 0.0]);
    assert_eq!(client.selected.units, [EntityId(1)]);
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn scout_margin_is_measured_on_screen_and_leaves_ground_for_moves() {
    for zoom in [0.5, 1.0, 2.0] {
        let mut client = fixture(zoom).await;
        client.village.buildings.clear();
        client
            .canvas
            .set_attribute("style", "width:1280px;height:720px")
            .unwrap();
        present(&mut client, 0);
        let index = client
            .rendered_frame
            .painted_units()
            .iter()
            .position(|u| u.id == EntityId(1))
            .unwrap();
        let [left, top, _, bottom] = client.rendered_frame.parts(index)[0].bounds;
        let edge = |gap| ScreenPoint {
            x: left - gap,
            y: (top + bottom) / 2.0,
        };
        let id = EntityId(1);
        assert_eq!(picking::unit(&client, edge(4.0)), None);
        assert_eq!(picking::actor(&client, edge(2.0)).map(|a| a.0), Some(id));
        let unit = picking::unit(&client, edge(2.0));
        assert_eq!(unit, Some(id));
        picking::click(&mut client, edge(2.0), unit, false);
        assert_eq!(client.selected.units, [id]);
        client.village.move_cursor = true;
        assert_eq!(picking::unit(&client, edge(2.0)), None);
        client.canvas.remove();
    }
}

#[wasm_bindgen_test]
async fn a_direct_building_hit_beats_the_scout_two_pixels_away() {
    let mut client = fixture(1.0).await;
    present(&mut client, 0);
    let index = client
        .rendered_frame
        .painted_units()
        .iter()
        .position(|u| u.id == EntityId(1))
        .unwrap();
    let [left, top, _, bottom] = client.rendered_frame.parts(index)[0].bounds;
    let point = ScreenPoint {
        x: left - 2.0,
        y: (top + bottom) / 2.0,
    };
    assert_eq!(picking::actor(&client, point), None);
    click(&mut client, [point.x - 640.0, point.y - 360.0]);
    assert_eq!(client.selected.building_id, Some(EntityId(8)));
    client.canvas.remove();
}
