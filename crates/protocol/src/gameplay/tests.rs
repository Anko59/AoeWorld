use super::*;
use aoe_core::TileCoord;

mod bridges;
mod delete;
mod fog;
mod formations;
mod garrison;
mod governor;
mod heroes;
mod queues;
mod vassal;

fn region() -> TileRect {
    TileRect::new(TileCoord::new(0, 0), TileCoord::new(8, 8))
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
            can_auto_scout: false,
            sergeant: false,
            cargo: 0,
            native_action: None,
            home_castle: None,
            managed_by: None,
            commanded_by: None,
            command: Default::default(),
            stance: Default::default(),
        };
        MAX_SUBSCRIBED_UNITS + 1
    ];
    // A view of any size is sent whole: what one message cannot hold follows in a tick.
    let view = ServerMessage::view((4, Tick(9)), &too_many, &[], &[]);
    let [
        ServerMessage::Snapshot { units: first, .. },
        ServerMessage::Tick {
            revision: 4,
            tick: Tick(9),
            changed_units: rest,
            ..
        },
    ] = &view[..]
    else {
        panic!("one snapshot and one tick");
    };
    assert_eq!((first.len(), rest.len()), (MAX_SUBSCRIBED_UNITS, 1));
    let small = ServerMessage::view((4, Tick(9)), &too_many[..2], &[], &[]);
    assert_eq!(small.len(), 1);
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
