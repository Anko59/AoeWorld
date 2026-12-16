use super::*;

#[wasm_bindgen_test]
async fn a_remembered_animal_on_explored_fog_is_pickable_and_huntable() {
    let mut client = minimap_orders::recorded().await;
    client.village.buildings.clear();
    let mut villager = client.units.get(&EntityId(1)).unwrap().clone();
    villager.id = EntityId(2);
    villager.kind = aoe_protocol::UnitKind::Villager;
    villager.player = owner(&client);
    villager.position = WorldPosition::from_tile_center(TileCoord::new(110, 110)).unwrap();
    client.units.insert(villager.id, villager);
    client.units.remove(&EntityId(1));
    client.primary = Some(EntityId(2));
    client.selected.units(vec![EntityId(2)]);
    let tile = TileCoord::new(98, 98);
    let animal = aoe_protocol::AnimalState {
        id: EntityId(7),
        kind: aoe_protocol::AnimalKind::Deer,
        owner: None,
        hp: 5,
        position: WorldPosition::from_tile_center(tile).unwrap(),
        task: aoe_protocol::AnimalTask::Idle,
        food_remaining: 100,
        target: None,
        facing: 0,
        moving: false,
        death_tick: None,
    };
    // Seen live first, then only remembered on explored (state 1) fog.
    assert!(client.fog.apply(aoe_protocol::FogState {
        revision: 1,
        tick: aoe_core::Tick(0),
        region: TileRect::from_xywh(98, 98, 1, 1),
        tiles: vec![2],
        overview: vec![],
        disabled: false,
    }));
    client.village.remember_animals(vec![animal]);
    client.village.remember_animals(Vec::new());
    assert!(client.fog.apply(aoe_protocol::FogState {
        revision: 2,
        tick: aoe_core::Tick(0),
        region: TileRect::from_xywh(98, 98, 1, 1),
        tiles: vec![1],
        overview: vec![],
        disabled: false,
    }));
    assert!(client.village.animals.is_empty());
    present(&mut client, 0);
    let foot = crate::playground::game::map::screen_position(&client, [98.5, 98.5]);
    let point = ScreenPoint {
        x: foot.x,
        y: foot.y - 2.0,
    };
    assert_eq!(
        picking::actor(&client, point),
        Some((EntityId(7), true, false)),
        "the remembered deer is under the pointer"
    );
    orders::at_pointer(&mut client, point, false);
    assert_eq!(
        minimap_orders::sent(&client),
        [Message::HuntOrder {
            sequence: 1,
            unit_ids: vec![EntityId(2)],
            animal_id: EntityId(7),
        }]
    );
    client.canvas.remove();
}
