use super::*;
use crate::playground::game::village::{orders, owner, picking};
use aoe_core::{ScreenPoint, TileCoord, TileRect};
use aoe_protocol::GameplayClientMessage as Message;
use aoe_protocol::{Age, BuildingKind, ConstructionState, GameplayBuildingState};
use aoe_rendering::{AtlasAddress, BuildingArt, BuildingPart, GameFrame};

#[path = "picking/allies.rs"]
mod allies;
#[path = "picking/alpha.rs"]
mod alpha;

fn building(id: u32, x: i32, y: i32) -> GameplayBuildingState {
    GameplayBuildingState {
        id: EntityId(id),
        player: PlayerId(1),
        kind: BuildingKind::TownCenter,
        footprint: TileRect::from_xywh(x, y, 4, 4),
        construction: ConstructionState::Complete,
        progress_permille: 1000,
        hp: 2400,
        max_hp: 2400,
        los: 8,
        food_remaining: None,
        production_queue: Vec::new(),

        last_hit: None,
        age: Age::Dark,
        flags: Default::default(),
        rally_point: None,
        farm_reseeds: 0,
        garrison: Vec::new(),
        bridge_span: None,
    }
}

pub(in super::super) async fn fixture(zoom: f64) -> Client {
    let scene = PreparedScene::new(
        Camera {
            center: [100.0, 100.0],
            zoom,
            viewport: [1280.0, 720.0],
            focus_elevation_meters: 0.0,
        },
        Vec::new(),
    );
    let mut client = client_with_backend(&scene, Some("canvas")).await;
    let frame = GameFrame {
        stream: 0,
        atlas: AtlasAddress::WHITE,
        size: [200.0, 160.0],
        anchor: [100.0, 140.0],
    };
    let part = BuildingPart {
        frame,
        animation: Vec::new(),
        angles: 1,
        replay_delay: 0.0,
        frame_rate: 0.0,
        offset: [0.0; 2],
        depth: 0.0,
    };
    client.art.compositions.push(BuildingArt {
        unit_id: 109,
        footprint: [4.0; 2],
        foundation_material: None,
        parts: vec![
            part.clone(),
            BuildingPart {
                frame: GameFrame {
                    stream: 0,
                    size: [40.0, 50.0],
                    anchor: [20.0, 40.0],
                    ..frame
                },
                offset: [-110.0, 20.0],
                ..part
            },
        ],
        states: Vec::new(),
        construction: Vec::new(),
        damage: Vec::new(),
    });
    let actor = GameFrame {
        stream: 0,
        size: [40.0, 80.0],
        anchor: [20.0, 70.0],
        ..frame
    };
    client.art.standing = vec![actor; 5];
    let scout_pose = crate::unit_visuals::Pose::ScoutStand as usize;
    client.art.actors.resize(scout_pose + 1, Vec::new());
    client.art.actors[scout_pose] = vec![actor; 16];
    client.art.resources[0] = vec![actor];
    let scout = client.units.get_mut(&EntityId(1)).unwrap();
    scout.position = WorldPosition::from_tile_center(TileCoord::new(98, 98)).unwrap();
    client.village.buildings.push(building(8, 98, 98));
    client
}

fn click(client: &mut Client, offset: [f64; 2]) {
    let point = ScreenPoint {
        x: 640.0 + offset[0] * client.camera.zoom,
        y: 360.0 + offset[1] * client.camera.zoom,
    };
    let unit = picking::unit(client, point);
    picking::click(client, point, unit, false);
}

#[wasm_bindgen_test]
async fn house_picking_keeps_the_displayed_workers_bounds_and_depth_until_the_next_frame() {
    for (displayed, incoming) in [
        (TileCoord::new(101, 101), TileCoord::new(98, 98)),
        (TileCoord::new(98, 98), TileCoord::new(101, 101)),
    ] {
        let mut client = fixture(1.0).await;
        client.art.compositions[0].unit_id = 70;
        client.art.compositions[0].footprint = [2.0; 2];
        client.art.actors.resize(167, Vec::new());
        client.art.actors[crate::unit_visuals::Pose::VillagerStand as usize] =
            vec![client.art.standing[0]; 16];
        client.village.buildings[0].kind = BuildingKind::House;
        client.village.buildings[0].footprint = TileRect::from_xywh(99, 99, 2, 2);
        let worker = client.units.get_mut(&EntityId(1)).unwrap();
        worker.kind = aoe_protocol::UnitKind::Villager;
        worker.position = WorldPosition::from_tile_center(displayed).unwrap();
        client.canvas.set_width(1280);
        client.canvas.set_height(720);
        let scene = prepare(&client);
        let actors = units(&client, &scene);
        let camera = SceneCamera {
            center: client.camera.center,
            zoom: client.camera.zoom,
            viewport: client.camera.viewport,
            focus_elevation_meters: client.camera.focus_elevation_meters,
        };
        assert!(
            crate::playground::game::map::render_cache::render_if_changed(
                &mut client,
                &scene,
                &actors,
                &[],
                camera,
                0,
                false,
            )
            .unwrap()
        );

        // A network/interpolation update can arrive while the GPU throttles
        // submissions. AoE2 picking must still follow the displayed worker,
        // including its body rectangle, even behind the roof.
        client.units.get_mut(&EntityId(1)).unwrap().position =
            WorldPosition::from_tile_center(incoming).unwrap();
        let y = if displayed.x == 101 { 20.0 } else { -90.0 };
        click(&mut client, [0.0, y]);
        assert_eq!(client.selected.units, [EntityId(1)]);
        client.canvas.remove();
    }
}

#[wasm_bindgen_test]
async fn town_center_roof_center_and_bottom_left_annex_select_the_rendered_building() {
    for zoom in [0.5, 1.0, 2.0] {
        let mut client = fixture(zoom).await;
        // Native main body reaches 187 px above and 27 px below its hotspot;
        // the left annex is offset outside the ground footprint.
        client.units.clear();
        for offset in [[0.0, -150.0], [0.0, 0.0], [-145.0, 20.0]] {
            click(&mut client, offset);
            assert_eq!(
                client.selected.building_id,
                Some(EntityId(8)),
                "zoom {zoom}, {offset:?}"
            );
            assert!(client.selected.units.is_empty());
        }
        client.canvas.remove();
        let mut client = fixture(zoom).await;
        // The upper click overlaps the scout behind the roof.
        click(&mut client, [0.0, -90.0]);
        assert_eq!(client.selected.units, [EntityId(1)]);
        client.canvas.remove();
    }
}

#[wasm_bindgen_test]
async fn ground_farms_remain_selectable_and_do_not_hide_units() {
    let mut client = fixture(1.0).await;
    client.village.buildings[0].kind = BuildingKind::Farm;
    client.village.buildings[0].footprint = TileRect::from_xywh(99, 99, 3, 3);
    click(&mut client, [0.0, 0.0]);
    assert_eq!(client.selected.building_id, Some(EntityId(8)));
    client.units.get_mut(&EntityId(1)).unwrap().position =
        WorldPosition::from_tile_center(TileCoord::new(100, 100)).unwrap();
    click(&mut client, [0.0, 32.0]);
    assert_eq!(client.selected.units, [EntityId(1)]);
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn scenery_never_hides_the_building_behind_it() {
    let mut client = fixture(1.0).await;
    let scout = client.units.get_mut(&EntityId(1)).unwrap();
    scout.position = WorldPosition::from_tile_center(TileCoord::new(101, 101)).unwrap();
    click(&mut client, [0.0, 20.0]);
    assert_eq!(
        client.selected.units,
        [EntityId(1)],
        "a foreground scout wins"
    );
    // Only a selected villager works resources; any other click belongs to
    // the building under the pointer.
    client.units.get_mut(&EntityId(1)).unwrap().kind = aoe_protocol::UnitKind::Villager;
    client.units.get_mut(&EntityId(1)).unwrap().position =
        WorldPosition::from_tile_center(TileCoord::new(80, 80)).unwrap();
    client.selected.units(vec![EntityId(1)]);
    let berry =
        aoe_map::ResourceNode::starting(TileCoord::new(98, 98), aoe_map::ResourceKind::Food)
            .unwrap();
    client.resources.apply(aoe_protocol::ResourceState {
        snapshot_page: None,
        subscription_revision: 1,
        from_revision: None,
        revision: 0,
        changes: vec![aoe_protocol::ResourceAmount {
            id: berry.id,
            remaining: berry.initial_amount,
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
    click(&mut client, [0.0, -90.0]);
    assert_eq!(
        client.selected.resource_id, None,
        "berries hidden by the nearer roof do not take the click, even for a villager"
    );
    assert_eq!(client.selected.building_id, Some(EntityId(8)));
    assert_eq!(
        picking::resource(&client, ScreenPoint { x: 640.0, y: 270.0 }),
        None
    );
    let foreground =
        aoe_map::ResourceNode::starting(TileCoord::new(100, 101), aoe_map::ResourceKind::Food)
            .unwrap();
    client.resources.apply(aoe_protocol::ResourceState {
        snapshot_page: None,
        subscription_revision: 1,
        from_revision: None,
        revision: 1,
        changes: vec![aoe_protocol::ResourceAmount {
            id: foreground.id,
            remaining: foreground.initial_amount,
        }],
    });
    client.selected = Default::default();
    click(&mut client, [-48.0, 20.0]);
    assert_eq!(
        client.selected.building_id,
        Some(EntityId(8)),
        "with no villager selected the building behind the berries is picked"
    );
    assert_eq!(client.selected.resource_id, None);
    client.resources.clear();
    client.village.buildings.push(building(9, 99, 99));
    client.village.buildings.reverse();
    click(&mut client, [0.0, -40.0]);
    assert_eq!(
        client.selected.building_id,
        Some(EntityId(9)),
        "depth wins over storage order"
    );
    client.village.buildings[0].footprint = client.village.buildings[1].footprint;
    click(&mut client, [0.0, -40.0]);
    assert_eq!(
        client.selected.building_id,
        Some(EntityId(9)),
        "equal depths follow the renderer's entity ID tie break"
    );
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn enemy_unit_behind_tree_remains_an_attack_target() {
    let mut client = fixture(1.0).await;
    client.village.buildings.clear();
    let mut primary = client.units.get(&EntityId(1)).unwrap().clone();
    primary.id = EntityId(2);
    primary.position = WorldPosition::from_tile_center(TileCoord::new(110, 110)).unwrap();
    client.units.insert(primary.id, primary);
    client.primary = Some(EntityId(2));
    let enemy = if owner(&client) == PlayerId(1) {
        PlayerId(2)
    } else {
        PlayerId(1)
    };
    client.units.get_mut(&EntityId(1)).unwrap().player = enemy;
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
    let point = ScreenPoint { x: 640.0, y: 270.0 };
    assert_eq!(
        picking::actor(&client, point),
        Some((EntityId(1), false, true))
    );
    allies::verify_attackability(&mut client, enemy, point);
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn gold_behind_a_tree_remains_a_resource_target() {
    let mut client = fixture(1.0).await;
    client.units.clear();
    client.village.buildings.clear();
    let frame = client.art.resources[0][0];
    client.art.resources[1] = vec![GameFrame {
        stream: 0,
        size: [40.0, 160.0],
        anchor: [20.0, 150.0],
        ..frame
    }];
    client.art.resources[2] = vec![frame];
    let tree = aoe_map::ResourceNode::starting(TileCoord::new(99, 99), aoe_map::ResourceKind::Wood)
        .unwrap();
    let gold = aoe_map::ResourceNode::starting(TileCoord::new(98, 98), aoe_map::ResourceKind::Gold)
        .unwrap();
    client.resources.apply(aoe_protocol::ResourceState {
        snapshot_page: None,
        subscription_revision: 1,
        from_revision: None,
        revision: 0,
        // Tree identities now carry the species in bits 40+, so a wood node
        // sorts after gold; the wire requires ascending identities.
        changes: [gold, tree]
            .into_iter()
            .map(|node| aoe_protocol::ResourceAmount {
                id: node.id,
                remaining: node.initial_amount,
            })
            .collect(),
    });
    client.fog.apply(aoe_protocol::FogState {
        revision: 1,
        tick: aoe_core::Tick(0),
        region: TileRect::from_xywh(0, 0, 1, 1),
        tiles: vec![],
        overview: vec![],
        disabled: true,
    });
    assert_eq!(
        picking::resource(&client, ScreenPoint { x: 640.0, y: 220.0 }),
        Some((gold.id, aoe_protocol::ResourceKind::Gold))
    );
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn a_tree_behind_an_enemy_building_yields_selection_and_orders() {
    let mut client = fixture(1.0).await;
    client.units.clear();
    let enemy = if owner(&client) == PlayerId(1) {
        PlayerId(2)
    } else {
        PlayerId(1)
    };
    client.village.buildings[0].player = enemy;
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
    // Nobody is selected: the tree behind the roof must not swallow the click
    // or an attack order meant for the enemy building.
    click(&mut client, [0.0, -90.0]);
    assert_eq!(client.selected.resource_id, None);
    assert_eq!(client.selected.building_id, Some(EntityId(8)));
    assert_eq!(
        picking::enemy_building(&client, ScreenPoint { x: 640.0, y: 270.0 }),
        Some(EntityId(8))
    );
    assert_eq!(
        picking::resource(&client, ScreenPoint { x: 640.0, y: 180.0 }),
        None
    );
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn completed_farm_has_a_work_cursor_for_a_selected_villager() {
    let mut client = fixture(1.0).await;
    client.units.get_mut(&EntityId(1)).unwrap().kind = aoe_protocol::UnitKind::Villager;
    client.selected.units(vec![EntityId(1)]);
    let owner = owner(&client);
    let farm = &mut client.village.buildings[0];
    farm.kind = BuildingKind::Farm;
    farm.player = owner;
    farm.footprint = TileRect::from_xywh(99, 99, 3, 3);
    farm.food_remaining = Some(175);
    client.pointer = Some(ScreenPoint { x: 640.0, y: 360.0 });
    let values = crate::playground::game::village::presentation::values(
        &client,
        f64::from(client.canvas.client_width()) / f64::from(client.canvas.width()),
    );
    assert_eq!(
        values[3], 2.0,
        "a usable farm must not show forbidden feedback"
    );
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn building_portrait_removal_keeps_the_remaining_building_selected() {
    let mut client = fixture(1.0).await;
    client.village.buildings.push(building(9, 103, 103));
    client.selected.building(EntityId(8));
    client.selected.buildings.push(EntityId(9));
    crate::playground::game::village::selection::portrait(&mut client, EntityId(8), true, false);
    assert_eq!(client.selected.building_id, Some(EntityId(9)));
    assert_eq!(client.selected.buildings, [EntityId(9)]);
    assert!(client.selected.units.is_empty());
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn road_ground_paints_only_complete_tiles_and_remains_selectable() {
    let mut client = fixture(1.0).await;
    let mut road = building(77, 99, 99);
    road.kind = BuildingKind::Road;
    road.footprint = TileRect::from_xywh(99, 99, 1, 1);
    let mut terrain = vec![SceneTerrain {
        position: [99.5, 99.5],
        material: 0,
        elevation_meters: 0.0,
        surface: aoe_rendering::SceneTerrainSurface::flat(0.0),
        appearance: None,
    }];
    road.construction = ConstructionState::UnderConstruction;
    roads::paint(&mut terrain, &[road.clone()]);
    assert_eq!(terrain[0].material, 0);
    road.construction = ConstructionState::Complete;
    roads::paint(&mut terrain, &[road.clone()]);
    assert_eq!(terrain[0].material, 18);
    client.village.buildings = vec![road];
    let point = super::super::screen_position(&client, [99.5, 99.5]);
    picking::click(&mut client, point, None, false);
    assert_eq!(client.selected.building_id, Some(EntityId(77)));
    client.canvas.remove();
}

#[path = "../../../village/tests/minimap_orders.rs"]
mod minimap_orders;
#[path = "picking/remembered.rs"]
mod remembered;
#[path = "resource_picking.rs"]
mod resource_picking;
