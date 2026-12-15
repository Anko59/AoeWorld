use super::*;
use crate::gameplay::{FieldHero, HeroCard, RangerCommand, RangerIntent, RangerStatus};
use aoe_core::TileCoord;

fn order(command: RangerCommand) -> ClientMessage {
    ClientMessage::RangerOrder {
        sequence: 1,
        ranger_id: EntityId(9),
        command,
    }
}

#[test]
fn ranger_orders_round_trip_and_refuse_off_map_places() {
    for command in [
        RangerCommand::Sweep {
            at: TileCoord::new(40, 50),
        },
        RangerCommand::Watch {
            at: TileCoord::new(3, 4),
        },
        RangerCommand::Release,
    ] {
        let message = order(command);
        let bytes = encode_client(&message).unwrap();
        assert_eq!(decode_client(&bytes).unwrap(), message);
    }
    for command in [
        RangerCommand::Sweep {
            at: TileCoord::new(-1, 3),
        },
        RangerCommand::Watch {
            at: TileCoord::new(3, -1),
        },
    ] {
        assert!(encode_client(&order(command)).is_err());
    }
}

fn card(crew: u8) -> RangerStatus {
    RangerStatus {
        crew,
        sighted: 3,
        last_sighting: Some(TileCoord::new(10, 12)),
        held_by_king: true,
        intent: Some(RangerIntent::Sweep(TileCoord::new(20, 20))),
    }
}

fn state(heroes: Vec<FieldHero>) -> ServerMessage {
    let mut message = super::abbot::state(Vec::new());
    if let ServerMessage::Snapshot { players, .. } = &mut message {
        players[0].field_heroes = heroes;
    }
    message
}

fn hero(id: u32, card: RangerStatus) -> FieldHero {
    FieldHero {
        id: EntityId(id),
        card: HeroCard::Ranger(card),
    }
}

#[test]
fn a_ranger_card_stays_within_its_crew_and_its_intent_is_held_only_when_it_exists() {
    let ok = state(vec![hero(2, card(8)), hero(5, card(0))]);
    let bytes = encode_server(&ok).unwrap();
    assert_eq!(decode_server(&bytes).unwrap(), ok);
    assert!(
        encode_server(&state(vec![hero(2, card(9))])).is_err(),
        "more scouts than a Ranger leads"
    );
    let mut held_without_intent = card(1);
    held_without_intent.intent = None;
    assert!(encode_server(&state(vec![hero(2, held_without_intent)])).is_err());
    let mut off_map = card(1);
    off_map.last_sighting = Some(TileCoord::new(-4, 0));
    assert!(encode_server(&state(vec![hero(2, off_map)])).is_err());
}
