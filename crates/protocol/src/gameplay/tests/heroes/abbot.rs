use super::*;
use crate::gameplay::{AbbotCommand, AbbotIntent, AbbotStatus, FieldHero, HeroCard};
use aoe_core::TileCoord;

fn order(command: AbbotCommand) -> ClientMessage {
    ClientMessage::AbbotOrder {
        sequence: 1,
        abbot_id: EntityId(9),
        command,
    }
}

#[test]
fn abbot_orders_round_trip_and_refuse_off_map_towns() {
    for command in [
        AbbotCommand::AttachCaptain {
            captain: EntityId(4),
        },
        AbbotCommand::AttachTown {
            at: TileCoord::new(40, 50),
        },
        AbbotCommand::CollectRelics,
        AbbotCommand::Release,
    ] {
        let message = order(command);
        let bytes = encode_client(&message).unwrap();
        assert_eq!(decode_client(&bytes).unwrap(), message);
    }
    let off_map = order(AbbotCommand::AttachTown {
        at: TileCoord::new(-1, 3),
    });
    assert!(encode_client(&off_map).is_err());
}

fn card(crew: u8) -> AbbotStatus {
    AbbotStatus {
        crew,
        carrying: crew.min(2),
        held_by_king: true,
        intent: Some(AbbotIntent::AttachCaptain(EntityId(3))),
    }
}

pub(super) fn state(heroes: Vec<FieldHero>) -> ServerMessage {
    ServerMessage::Snapshot {
        revision: 1,
        tick: Tick(0),
        units: vec![],
        buildings: vec![],
        players: vec![GameplayPlayerState {
            reserve: Default::default(),
            player: PlayerId(0),
            stockpile: Stockpile::default(),
            population_used: 0,
            population_cap: 0,
            age: Age::Dark,
            researched: 0,
            market_prices: MarketPrices::default(),
            recent_deliveries: [0; 4],
            unit_counts: [0; UnitKind::COUNT],
            held_tiles: 0,
            held_share_ppm: 0,
            food_upkeep_per_minute: 0,
            food_upkeep_shortage: false,
            wood_upkeep_per_minute: 0,
            wood_upkeep_shortage: false,
            field_heroes: heroes,
            blocked_research: 0,
            research_discounts: Vec::new(),
            spies: Default::default(),
        }],
    }
}

fn hero(id: u32, card: AbbotStatus) -> FieldHero {
    FieldHero {
        id: EntityId(id),
        card: HeroCard::Abbot(card),
    }
}

#[test]
fn an_abbot_card_stays_within_its_crew_and_is_listed_once_in_id_order() {
    let ok = state(vec![hero(2, card(10)), hero(5, card(0))]);
    let bytes = encode_server(&ok).unwrap();
    assert_eq!(decode_server(&bytes).unwrap(), ok);
    assert!(
        encode_server(&state(vec![hero(2, card(11))])).is_err(),
        "more monks than an Abbot leads"
    );
    let mut carrying_too_many = card(1);
    carrying_too_many.carrying = 2;
    assert!(encode_server(&state(vec![hero(2, carrying_too_many)])).is_err());
    let mut held_without_intent = card(1);
    held_without_intent.intent = None;
    assert!(encode_server(&state(vec![hero(2, held_without_intent)])).is_err());
    assert!(
        encode_server(&state(vec![hero(5, card(1)), hero(2, card(1))])).is_err(),
        "out of id order"
    );
    assert!(encode_server(&state(vec![hero(2, card(1)), hero(2, card(1))])).is_err());
}
