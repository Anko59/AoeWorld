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

#[wasm_bindgen_test]
async fn a_spectator_who_chooses_a_player_is_shown_that_player_at_once() {
    use crate::playground::game::everything;
    use aoe_protocol::GameplayClientMessage as Message;

    let mut client = minimap_orders::recorded().await;
    client.watching.spectator = true;
    client.watching.everything = true;
    assert_ne!(owner(&client), PlayerId(7));
    let document = client.document.clone();
    let panel = document.create_element("div").unwrap();
    panel.set_id("spectator");
    document.body().unwrap().append_child(&panel).unwrap();
    let shared = std::rc::Rc::new(std::cell::RefCell::new(client));
    everything::listen(&shared).unwrap();
    panel.set_attribute("data-player", "7").unwrap();
    let tell = |event| {
        let event = web_sys::Event::new(event).unwrap();
        panel.dispatch_event(&event).unwrap();
    };
    tell("choose");
    let client = shared.borrow();
    assert_eq!(owner(&client), PlayerId(7));
    let sent = minimap_orders::sent(&client);
    assert!(matches!(
        sent[..],
        [
            Message::Watch {
                player: PlayerId(7)
            },
            Message::SeeEverything { on: false },
            Message::Subscribe { .. }
        ]
    ));
    drop(client);
    // Following an army tells the page again and again: nothing new to ask for.
    tell("watch");
    let client = shared.borrow();
    assert!(minimap_orders::sent(&client).is_empty());
    panel.remove();
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn a_player_sees_the_whole_map_and_then_their_own_view_again() {
    use crate::playground::game::everything;
    use aoe_protocol::GameplayClientMessage as Message;

    let mut client = minimap_orders::recorded().await;
    for expected in [true, false] {
        everything::toggle(&mut client);
        let sent = minimap_orders::sent(&client);
        let asked = sent.iter().find_map(|message| match message {
            Message::SeeEverything { on } => Some(*on),
            _ => None,
        });
        assert_eq!(asked, Some(expected));
    }
    client.canvas.remove();
}
