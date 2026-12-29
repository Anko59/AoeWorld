use super::*;
use crate::playground::game::capture::{self, ChunkCounts};

const GROUND: ChunkCounts = ChunkCounts {
    pending: 48,
    failed: 0,
};

fn draw(client: &mut Client) {
    let scene = prepare(client);
    let camera = SceneCamera {
        center: client.camera.center,
        zoom: client.camera.zoom,
        viewport: client.camera.viewport,
        focus_elevation_meters: client.camera.focus_elevation_meters,
    };
    client.rendered_frame.invalidate();
    let drawn = crate::playground::game::map::render_cache::render_if_changed(
        client,
        &scene,
        &[],
        &[],
        camera,
        0,
        false,
    );
    assert!(drawn.unwrap());
}

/// What the page says at the end of an animation frame that drew nothing.
fn after_skip(client: &mut Client, ground: ChunkCounts) -> bool {
    client.capture.current_view = false;
    published(client, ground)
}

fn published(client: &mut Client, ground: ChunkCounts) -> bool {
    capture::update(client, ground);
    client.canvas.get_attribute("data-view-painted").as_deref() == Some("true")
}

#[wasm_bindgen_test]
async fn a_skipped_frame_keeps_saying_painted_only_while_the_picture_is_the_view() {
    let mut client = fixture(1.0).await;
    client.sent_region = Some(TileRect::from_xywh(
        0,
        0,
        client.config.width_tiles,
        client.config.height_tiles,
    ));
    client.sent_unit_zoom = true;
    (client.asked, client.revision) = (1, 1);
    client.capture.snapshot_revision = Some(1);
    assert!(!after_skip(&mut client, GROUND), "nothing is drawn yet");

    draw(&mut client);
    assert!(published(&mut client, GROUND));
    for _ in 0..3 {
        assert!(
            after_skip(&mut client, GROUND),
            "the picture is still on screen"
        );
    }

    let arrived = ChunkCounts::default();
    assert!(
        !after_skip(&mut client, arrived),
        "ground that arrived is not in the picture"
    );
    draw(&mut client);
    assert!(published(&mut client, arrived));

    let center = client.camera.center;
    client.camera.center[0] += 1.0;
    assert!(!after_skip(&mut client, arrived), "the camera moved");
    client.camera.center = center;
    assert!(after_skip(&mut client, arrived));

    (client.asked, client.revision) = (2, 2);
    client.capture.snapshot_revision = Some(2);
    assert!(
        !after_skip(&mut client, arrived),
        "the new view's units are not in the picture"
    );
    draw(&mut client);
    assert!(published(&mut client, arrived));

    client.rendered_frame.clear();
    assert!(!after_skip(&mut client, arrived), "the picture was dropped");
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn building_hud_uses_the_camera_strips_and_keeps_remote_selection() {
    let mut client = fixture(1.0).await;
    client.canvas.set_width(1280);
    client.camera.viewport[0] = 1280.;
    let mut road = building(9, 100, 100);
    road.kind = BuildingKind::Road;
    let known = vec![
        building(8, 98, 98),
        road,
        building(10, 800, 100),
        building(11, 900, 100),
    ];
    super::super::super::replace_buildings(&mut client, known);
    client.selected.building(EntityId(11));
    client.selected.buildings = vec![EntityId(8), EntityId(11)];
    let ids = |overview| {
        client
            .presentation
            .hud_buildings(&client, 1., overview)
            .map(|building| building.id.0)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(false), [8, 9, 10, 11], "no index yet");
    assert_eq!(ids(true), [8, 11]);
    assert!(
        client
            .presentation
            .building(&client.village.buildings, EntityId(9))
            .is_some()
    );
    assert_eq!(ids(false), [8, 9, 11]);
    assert_eq!(ids(true), [8, 11]);
    // Higher IDs append without invalidating the index. In contrast an
    // older building newly seen between two of them shifts their rows.
    let mut more = client.village.buildings.clone();
    more[0].hp -= 1;
    more.push(building(15, 98, 97));
    super::super::super::replace_buildings(&mut client, more.clone());
    assert!(client.presentation.sites.get().is_some());
    let visible: Vec<_> = client
        .presentation
        .hud_buildings(&client, 1., false)
        .map(|building| building.id.0)
        .collect();
    assert_eq!(visible, [8, 9, 11, 15]);
    more.insert(4, building(14, 99, 99));
    super::super::super::replace_buildings(&mut client, more);
    assert!(client.presentation.sites.get().is_none());
    client.canvas.remove();
}

#[wasm_bindgen_test]
fn paving_uses_the_observed_age_and_reaches_only_finished_entrances() {
    let mut road = building(77, 99, 99);
    road.kind = BuildingKind::Road;
    road.footprint = TileRect::from_xywh(99, 99, 1, 1);
    let mut gate = building(78, 100, 98);
    gate.kind = BuildingKind::PalisadeGate;
    gate.footprint = TileRect::from_xywh(100, 98, 1, 4);
    let paint = |buildings: &[GameplayBuildingState]| {
        let mut terrain = [SceneTerrain {
            position: [99.5, 99.5],
            material: 2,
            elevation_meters: 0.0,
            surface: aoe_rendering::SceneTerrainSurface::flat(0.0),
            appearance: None,
        }];
        roads::paint(&mut terrain, buildings);
        terrain[0].appearance.unwrap().road
    };
    for (age, style) in [
        (Age::Dark, 1u16),
        (Age::Feudal, 2),
        (Age::Castle, 0),
        (Age::Imperial, 0),
    ] {
        road.age = age;
        let base = style << 9 | 1;
        assert_eq!(paint(std::slice::from_ref(&road)), base);
        assert_eq!(paint(&[road.clone(), building(79, 100, 99)]), base | 2);
        gate.construction = ConstructionState::UnderConstruction;
        assert_eq!(paint(&[gate.clone(), road.clone()]), base);
        gate.construction = ConstructionState::Complete;
        assert_eq!(paint(&[gate.clone(), road.clone()]), base | 2);
    }
}

#[wasm_bindgen_test]
fn a_road_meets_the_finished_bridge_at_the_bank() {
    let mut road = building(77, 99, 99);
    road.kind = BuildingKind::Road;
    road.footprint = TileRect::from_xywh(99, 99, 1, 1);
    let mut bridge = building(78, 100, 99);
    bridge.kind = BuildingKind::Bridge;
    let span = aoe_core::BridgeSpan::new(TileCoord::new(100, 99), TileCoord::new(104, 99)).unwrap();
    bridge.footprint = span.footprint();
    bridge.bridge_span = Some(span);
    for (state, links) in [
        (ConstructionState::UnderConstruction, 1),
        (ConstructionState::Complete, 3),
    ] {
        let mut terrain = [SceneTerrain {
            position: [99.5, 99.5],
            material: 2,
            elevation_meters: 0.0,
            surface: aoe_rendering::SceneTerrainSurface::flat(0.0),
            appearance: None,
        }];
        bridge.construction = state;
        roads::paint(&mut terrain, &[road.clone(), bridge.clone()]);
        assert_eq!(terrain[0].appearance.unwrap().road & 511, links);
    }
}
