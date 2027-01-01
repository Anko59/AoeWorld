//! The war camp placed close up, through the click that places any building.
use super::*;
use crate::playground::game::village::construction::{self, compound};
use aoe_core::Tick;
use aoe_protocol::{Age, FogState, GameplayPlayerState, Stockpile};

const RICH: Stockpile = Stockpile {
    food: 100_000,
    wood: 100_000,
    gold: 100_000,
    stone: 100_000,
};

/// The orders one click gives while the camp stays armed: builders and origin.
fn click(client: &mut Client) -> Vec<(Vec<EntityId>, BuildingKind, TileCoord)> {
    construction::place(client, ScreenPoint { x: 640.0, y: 200.0 }, false, true);
    sent(client)
        .into_iter()
        .map(|order| match order {
            Message::BuildOrder {
                builder_ids,
                kind,
                origin,
                ..
            } => (builder_ids, kind, origin),
            other => panic!("not an ordinary building order: {other:?}"),
        })
        .collect()
}

#[wasm_bindgen_test]
async fn a_war_camp_close_up_loses_only_the_site_a_bush_stands_on() {
    let mut client = recorded().await;
    let crew: Vec<_> = (0..3)
        .map(|i| {
            add(
                &mut client,
                20 + i,
                UnitKind::Villager,
                [120 + i as i32, 120],
            )
        })
        .collect();
    client.selected.units(crew.clone());
    let player = client.units[&crew[0]].player;
    client.village.viewer.set(Some(player));
    client.village.players = vec![GameplayPlayerState {
        reserve: Default::default(),
        player,
        age: Age::Dark,
        researched: 0,
        stockpile: RICH,
        population_used: 1,
        population_cap: 5,
        recent_deliveries: [0; 4],
        unit_counts: [0; UnitKind::COUNT],
        held_tiles: 0,
        held_share_ppm: 0,
        food_upkeep_per_minute: 0,
        food_upkeep_shortage: false,
        wood_upkeep_per_minute: 0,
        wood_upkeep_shortage: false,
        field_heroes: Vec::new(),
        blocked_research: 0,
        research_discounts: Vec::new(),
        spies: Default::default(),
        market_prices: Default::default(),
    }];
    client.fog.apply(FogState {
        revision: 1,
        tick: Tick(0),
        region: TileRect::from_xywh(0, 0, 1, 1),
        tiles: vec![],
        overview: vec![],
        disabled: true,
    });
    compound::arm_compound(&mut client, 0, 5);
    let free = click(&mut client);
    assert!(free.len() > 6, "a camp with its houses: {free:?}");
    for villager in &crew {
        assert!(free.iter().any(|(gang, ..)| gang.contains(villager)));
    }
    let (_, _, taken) = free[2];
    berries(&mut client, taken);
    let left: Vec<_> = free.iter().map(|order| order.2).collect();
    let now: Vec<_> = click(&mut client).iter().map(|order| order.2).collect();
    let kept: Vec<_> = left.into_iter().filter(|&at| at != taken).collect();
    assert_eq!(now, kept, "the rest of the camp stands where it did");
    assert!(client.village.pending_far_builds.is_empty());

    compound::arm_compound(&mut client, 0, 100);
    assert!(click(&mut client).len() > 100, "no smaller camp than asked");
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn a_mixed_click_seats_the_king_and_unloads_the_worker() {
    use aoe_protocol::{CarriedResource, ResourceKind};

    let mut client = recorded().await;
    client.village.viewer.set(Some(PlayerId(1)));
    client.units.get_mut(&EntityId(1)).unwrap().position = center(80, 80);
    let king = add(&mut client, 20, UnitKind::King, [90, 90]);
    let worker = add(&mut client, 21, UnitKind::Villager, [91, 90]);
    client.units.get_mut(&worker).unwrap().carried = Some(CarriedResource {
        kind: ResourceKind::Wood,
        amount: 4,
    });
    client.selected.units(vec![king, worker]);
    let point = ScreenPoint { x: 640.0, y: 360.0 };
    orders::at_pointer(&mut client, point, false);
    let messages = sent(&client);
    assert_eq!(messages.len(), 2);
    assert!(messages.iter().any(|m| matches!(m,
        Message::DropOffSelectionOrder { entity_ids, building_id: EntityId(8), .. }
        if entity_ids == &[worker]
    )));
    assert!(messages.iter().any(|m| matches!(m,
        Message::GarrisonOrder { entity_id, building_id: EntityId(8), .. }
        if *entity_id == king
    )));

    client.village.garrison_cursor = true;
    orders::at_pointer(&mut client, point, false);
    assert!(matches!(
        sent(&client).as_slice(),
        [Message::GarrisonSelectionOrder { entity_ids, building_id: EntityId(8), .. }]
        if entity_ids == &[king, worker]
    ));
    client.canvas.remove();
}
