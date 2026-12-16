use super::*;
use aoe_rendering::SceneResource;

fn amount(client: &mut Client, node: aoe_map::ResourceNode, remaining: u16, revision: u64) {
    assert!(client.resources.apply(aoe_protocol::ResourceState {
        snapshot_page: None,
        subscription_revision: 1,
        from_revision: None,
        revision,
        changes: vec![aoe_protocol::ResourceAmount {
            id: node.id,
            remaining
        }],
    }));
}

fn present(client: &mut Client, resources: &[SceneResource]) {
    let scene = prepare(client);
    let camera = SceneCamera {
        center: client.camera.center,
        zoom: client.camera.zoom,
        viewport: client.camera.viewport,
        focus_elevation_meters: client.camera.focus_elevation_meters,
    };
    assert!(
        crate::playground::game::map::render_cache::render_if_changed(
            client,
            &scene,
            &[],
            resources,
            camera,
            0,
            false,
        )
        .unwrap()
    );
}

#[wasm_bindgen_test]
async fn presented_picking_waits_for_resource_pixels_and_rejects_exhausted_nodes() {
    let mut client = fixture(1.0).await;
    client.units.clear();
    client.village.buildings.clear();
    client.canvas.set_width(1280);
    client.canvas.set_height(720);
    client.fog.apply(aoe_protocol::FogState {
        revision: 1,
        tick: aoe_core::Tick(0),
        region: TileRect::from_xywh(0, 0, 1, 1),
        tiles: vec![],
        overview: vec![],
        disabled: true,
    });
    present(&mut client, &[]);
    let berry =
        aoe_map::ResourceNode::starting(TileCoord::new(98, 98), aoe_map::ResourceKind::Food)
            .unwrap();
    amount(&mut client, berry, berry.initial_amount, 1);
    // This point is in the berry's body, outside its ground tile. A resource
    // delta must not expose a new sprite hitbox while a frame is still pending.
    let point = ScreenPoint { x: 640.0, y: 210.0 };
    let ground = crate::playground::game::map::world_at_screen(&client, point).unwrap();
    assert_ne!(
        ground.map(|v| v.floor() as i32),
        [berry.tile.x, berry.tile.y]
    );
    assert_eq!(picking::resource(&client, point), None);
    let resources = crate::playground::game::map::scene_resources(&client);
    assert_eq!(resources.len(), 1);
    present(&mut client, &resources);
    assert_eq!(
        picking::resource(&client, point),
        Some((berry.id, aoe_protocol::ResourceKind::Food))
    );
    assert!(client.resources.apply(aoe_protocol::ResourceState {
        snapshot_page: None,
        subscription_revision: 1,
        from_revision: None,
        revision: 2,
        changes: vec![],
    }));
    assert_eq!(
        picking::resource(&client, point),
        None,
        "replacement snapshots can remove starting nodes"
    );
    amount(&mut client, berry, 0, 3);
    assert_eq!(
        picking::resource(&client, point),
        None,
        "live depletion takes precedence over old pixels"
    );
    // A new view has no matching presented snapshot and must use fresh bounds.
    amount(&mut client, berry, berry.initial_amount, 4);
    client.camera.center[0] += 0.5;
    let anchor = crate::playground::game::map::screen_position(&client, [98.5, 98.5]);
    let point = ScreenPoint {
        x: anchor.x,
        y: anchor.y - 40.0,
    };
    assert_eq!(
        picking::resource(&client, point),
        Some((berry.id, aoe_protocol::ResourceKind::Food))
    );
    client.rendered_frame.clear();
    assert_eq!(
        picking::resource(&client, point),
        Some((berry.id, aoe_protocol::ResourceKind::Food))
    );
    client.canvas.remove();
}

fn foot_point(foot: ScreenPoint) -> ScreenPoint {
    ScreenPoint {
        x: foot.x,
        y: foot.y + 2.0,
    }
}

fn fog_off(client: &mut Client) {
    client.fog.apply(aoe_protocol::FogState {
        revision: 1,
        tick: aoe_core::Tick(0),
        region: TileRect::from_xywh(0, 0, 1, 1),
        tiles: vec![],
        overview: vec![],
        disabled: true,
    });
}

#[wasm_bindgen_test]
async fn a_tree_is_hit_through_its_hull_but_food_gold_and_stone_keep_their_tile() {
    use aoe_map::ResourceKind as Kind;
    let mut client = fixture(1.0).await;
    client.units.clear();
    client.village.buildings.clear();
    // Every kind draws the 40x80 frame anchored at (20, 70).
    let frame = client.art.resources[0][0];
    for slot in 1..4 {
        client.art.resources[slot] = vec![frame];
    }
    fog_off(&mut client);
    let nodes = [
        (Kind::Wood, 98, 98),
        (Kind::Food, 98, 104),
        (Kind::Gold, 104, 98),
        (Kind::Stone, 104, 104),
    ]
    .map(|(kind, x, y)| aoe_map::ResourceNode::starting(TileCoord::new(x, y), kind).unwrap());
    let mut changes: Vec<_> = nodes
        .iter()
        .map(|node| aoe_protocol::ResourceAmount {
            id: node.id,
            remaining: node.initial_amount,
        })
        .collect();
    changes.sort_by_key(|change| change.id);
    assert!(client.resources.apply(aoe_protocol::ResourceState {
        snapshot_page: None,
        subscription_revision: 1,
        from_revision: None,
        revision: 0,
        changes,
    }));
    for node in nodes {
        let foot = crate::playground::game::map::screen_position(
            &client,
            [f64::from(node.tile.x) + 0.5, f64::from(node.tile.y) + 0.5],
        );
        // Beside the trunk base: on the node's ground tile and inside its sprite
        // rectangle, but outside the ellipse and the base box.
        let ground = ScreenPoint {
            x: foot.x + 15.0,
            y: foot.y,
        };
        let crown = ScreenPoint {
            x: foot.x,
            y: foot.y - 30.0,
        };
        assert_eq!(
            picking::resource(&client, crown).map(|(id, _)| id),
            Some(node.id),
            "{:?} body",
            node.kind
        );
        assert_eq!(
            picking::resource(&client, foot_point(foot)).map(|(id, _)| id),
            Some(node.id),
            "{:?} foot",
            node.kind
        );
        let tile = picking::resource(&client, ground).map(|(id, _)| id);
        if node.kind == Kind::Wood {
            assert_eq!(
                tile, None,
                "a tree's ground tile outside its hull is ground"
            );
        } else {
            assert_eq!(tile, Some(node.id), "{:?} keeps its tile", node.kind);
        }
    }
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn a_villager_yields_the_resource_to_enemies_and_animals_but_not_to_friendly_workers() {
    let mut client = fixture(1.0).await;
    client.village.buildings.clear();
    let mut villager = client.units.get(&EntityId(1)).unwrap().clone();
    villager.id = EntityId(2);
    villager.kind = aoe_protocol::UnitKind::Villager;
    villager.position = WorldPosition::from_tile_center(TileCoord::new(110, 110)).unwrap();
    client.units.insert(villager.id, villager);
    client.primary = Some(EntityId(2));
    client.selected.units(vec![EntityId(2)]);
    let me = owner(&client);
    let enemy = if me == PlayerId(1) {
        PlayerId(2)
    } else {
        PlayerId(1)
    };
    let tree = aoe_map::ResourceNode::starting(TileCoord::new(98, 98), aoe_map::ResourceKind::Wood)
        .unwrap();
    amount(&mut client, tree, tree.initial_amount, 0);
    fog_off(&mut client);
    // The scout standing at the tree is the only unit under the pointer.
    let point = ScreenPoint { x: 640.0, y: 270.0 };
    let wood = Some((tree.id, aoe_protocol::ResourceKind::Wood));
    client.units.get_mut(&EntityId(1)).unwrap().player = enemy;
    super::present(&mut client, 0);
    assert_eq!(picking::resource(&client, point), None, "enemy to attack");
    client.units.get_mut(&EntityId(1)).unwrap().player = me;
    assert_eq!(picking::resource(&client, point), wood, "friendly worker");
    client.units.remove(&EntityId(1));
    client.village.animals.push(aoe_protocol::AnimalState {
        id: EntityId(7),
        kind: aoe_protocol::AnimalKind::Deer,
        owner: None,
        hp: 5,
        position: WorldPosition::from_tile_center(TileCoord::new(98, 98)).unwrap(),
        task: aoe_protocol::AnimalTask::Idle,
        food_remaining: 100,
        target: None,
        facing: 0,
        moving: false,
        death_tick: None,
    });
    super::present(&mut client, 0);
    let foot = crate::playground::game::map::screen_position(&client, [98.5, 98.5]);
    let foot = ScreenPoint {
        x: foot.x,
        y: foot.y - 2.0,
    };
    assert!(
        picking::actor(&client, foot).is_some_and(|actor| actor.1),
        "the deer is under the pointer"
    );
    assert_eq!(picking::resource(&client, foot), None, "animal to hunt");
    client.village.animals.clear();
    assert_eq!(
        picking::resource(&client, point),
        wood,
        "nothing else there"
    );
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn a_selected_own_building_rallies_to_a_resource_a_friendly_worker_stands_on() {
    let mut client = fixture(1.0).await;
    client.village.buildings.clear();
    client.village.buildings.push(building(8, 120, 120));
    client.village.buildings[0].player = owner(&client);
    client.selected.building(EntityId(8));
    let me = owner(&client);
    client.units.get_mut(&EntityId(1)).unwrap().player = me;
    let tree = aoe_map::ResourceNode::starting(TileCoord::new(98, 98), aoe_map::ResourceKind::Wood)
        .unwrap();
    amount(&mut client, tree, tree.initial_amount, 0);
    fog_off(&mut client);
    super::present(&mut client, 0);
    let point = ScreenPoint { x: 640.0, y: 270.0 };
    assert_eq!(
        picking::resource(&client, point),
        Some((tree.id, aoe_protocol::ResourceKind::Wood))
    );
    client.selected = Default::default();
    assert_eq!(picking::resource(&client, point), None, "nothing rallying");
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn a_villager_right_clicking_a_trees_foot_targets_the_tree() {
    let mut client = fixture(1.0).await;
    client.village.buildings.clear();
    let mut villager = client.units.get(&EntityId(1)).unwrap().clone();
    villager.id = EntityId(2);
    villager.kind = aoe_protocol::UnitKind::Villager;
    villager.position = WorldPosition::from_tile_center(TileCoord::new(110, 110)).unwrap();
    client.units.insert(villager.id, villager);
    client.primary = Some(EntityId(2));
    client.selected.units(vec![EntityId(2)]);
    // A tree frame with the foot at its bottom edge, as in the art.
    let frame = client.art.resources[0][0];
    client.art.resources[1] = vec![frame];
    // The scout stands higher on screen, behind the canopy, and is friendly.
    client.units.get_mut(&EntityId(1)).unwrap().player = owner(&client);
    client.units.get_mut(&EntityId(1)).unwrap().position =
        WorldPosition::from_tile_center(TileCoord::new(97, 97)).unwrap();
    let tree = aoe_map::ResourceNode::starting(TileCoord::new(98, 98), aoe_map::ResourceKind::Wood)
        .unwrap();
    amount(&mut client, tree, tree.initial_amount, 0);
    fog_off(&mut client);
    let foot = crate::playground::game::map::screen_position(&client, [98.5, 98.5]);
    for dy in [-4.0, 0.0, 4.0] {
        let point = ScreenPoint {
            x: foot.x,
            y: foot.y + dy,
        };
        assert_eq!(
            picking::resource(&client, point),
            Some((tree.id, aoe_protocol::ResourceKind::Wood)),
            "foot {dy:+}"
        );
    }
    client.canvas.remove();
}
