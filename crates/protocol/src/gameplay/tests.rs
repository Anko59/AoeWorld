use super::*;
use aoe_core::{Seed, TileCoord, WorldConfig};

mod bridges;
mod delete;
mod fog;
mod formations;
mod garrison;
mod queues;
mod vassal;

#[test]
fn civic_order_pins_the_current_wire_and_refuses_negative_sites() {
    let order = |at, receiver| ClientMessage::CivicOrder {
        sequence: 7,
        headquarters: EntityId(9),
        goal: aoe_core::CivicGoal::Watch,
        at,
        receiver,
    };
    let at = TileCoord::new(50, 37);
    let message = order(at, aoe_core::CivicReceiver::Realm);
    let bytes = [55, 7, 9, 8, 100, 74, 0];
    assert_eq!(encode_client(&message).unwrap(), bytes);
    assert_eq!(decode_client(&bytes).unwrap(), message);
    let local = order(at, aoe_core::CivicReceiver::Local(TileCoord::new(50, 36)));
    assert_eq!(
        encode_client(&local).unwrap(),
        [55, 7, 9, 8, 100, 74, 2, 100, 72]
    );
    for invalid in [
        order(TileCoord::new(-1, 37), aoe_core::CivicReceiver::Realm),
        order(at, aoe_core::CivicReceiver::Region(TileCoord::new(-1, 37))),
    ] {
        assert!(encode_client(&invalid).is_err());
        let bytes = postcard::to_allocvec(&invalid).unwrap();
        assert!(decode_client(&bytes).is_err());
    }
}

fn region() -> TileRect {
    TileRect::new(TileCoord::new(0, 0), TileCoord::new(8, 8))
}

#[test]
fn gameplay_messages_round_trip_independently_of_diagnostic_protocol() {
    let message = ClientMessage::MoveOrder {
        attack_move: false,
        sequence: 9,
        entity_id: EntityId(3),
        destination: WorldPosition::new(42, 84),
    };
    assert_eq!(
        decode_client(&encode_client(&message).unwrap()).unwrap(),
        message
    );
    let welcome = ServerMessage::Welcome {
        version: VERSION,
        world_id: 11,
        map_content_hash: None,
        map_metadata: None,
        width_tiles: WorldConfig::new(16_384, 16_384, Seed(1))
            .unwrap()
            .width_tiles,
        height_tiles: 16_384,
        coordinate_precision: 1_024,
        tick_hz: 20,
        primary_unit_id: EntityId(0),
        resume_token: ResumeToken([7; 24]),
    };
    assert_eq!(
        decode_server(&encode_server(&welcome).unwrap()).unwrap(),
        welcome
    );
    let reset = ServerMessage::WorldReset { world_id: 12 };
    assert_eq!(
        decode_server(&encode_server(&reset).unwrap()).unwrap(),
        reset
    );
    let acknowledgment = ServerMessage::CommandAck {
        sequence: 7,
        result: CommandResult::RejectedPathBudgetExceeded,
        applied_tick: Tick(3),
    };
    assert_eq!(
        decode_server(&encode_server(&acknowledgment).unwrap()).unwrap(),
        acknowledgment
    );
}

#[test]
fn gameplay_collections_are_bounded() {
    let too_many = vec![
        UnitState {
            id: EntityId(1),
            player: PlayerId(0),
            position: WorldPosition::new(0, 0),
            moving: false,
            planning: false,
            facing: 0,
            kind: UnitKind::Scout,
            task: UnitTask::Idle,
            carried: None,
            gathering: None,
            hp: 25,
            max_hp: 25,
            attack_target: None,
            last_hit: None,
            death_tick: None,
            hunt_target: None,
            death_hunt: None,
            auto_scout: false,
            sergeant: false,
            cargo_count: 0,
            native_action: None,
            home_castle: None,
            managed_by: None,
            commanded_by: None,
            general: None,
            stance: Default::default(),
        };
        MAX_SUBSCRIBED_UNITS + 1
    ];
    assert!(matches!(
        encode_server(&ServerMessage::Snapshot {
            revision: 1,
            tick: Tick(0),
            units: too_many,
            players: Vec::new(),
            buildings: Vec::new(),
        }),
        Err(Error::TooManyUnits)
    ));
    assert!(matches!(
        decode_client(&vec![0; MAX_MESSAGE + 1]),
        Err(Error::TooLarge)
    ));
    let _ = region();
}

mod slots;

#[test]
fn selection_orders_have_current_wire_and_bounded_unique_ids() {
    for (order, expected) in [
        (
            ClientMessage::StopOrder {
                sequence: 3,
                unit_ids: vec![EntityId(7), EntityId(9)],
            },
            vec![16, 3, 2, 7, 9],
        ),
        (
            ClientMessage::AutoScoutOrder {
                sequence: 3,
                unit_ids: vec![EntityId(7), EntityId(9)],
                enabled: true,
            },
            vec![23, 3, 2, 7, 9, 1],
        ),
    ] {
        assert_eq!(encode_client(&order).unwrap(), expected);
        assert_eq!(decode_client(&expected).unwrap(), order);
    }
    for unit_ids in [
        vec![],
        vec![EntityId(7), EntityId(7)],
        (0..=aoe_core::MAX_FORMATION_MEMBERS as u32)
            .map(EntityId)
            .collect(),
    ] {
        for order in [
            ClientMessage::StopOrder {
                sequence: 3,
                unit_ids: unit_ids.clone(),
            },
            ClientMessage::AutoScoutOrder {
                sequence: 3,
                unit_ids,
                enabled: true,
            },
        ] {
            assert!(encode_client(&order).is_err());
            assert!(decode_client(&postcard::to_allocvec(&order).unwrap()).is_err());
        }
    }
}

mod chat;
mod diplomacy;
mod relics;
