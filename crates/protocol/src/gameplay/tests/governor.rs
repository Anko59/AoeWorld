use super::*;
use crate::gameplay::{GovernorCommand, GovernorIntent, GovernorReport};
use aoe_core::{GovernorStop, ResourceKind, TileCoord};

fn order(command: GovernorCommand) -> ClientMessage {
    ClientMessage::GovernorOrder {
        sequence: 1,
        governor_id: EntityId(9),
        command,
    }
}

#[test]
fn governor_orders_round_trip_and_refuse_out_of_range_values() {
    let tile = TileCoord::new(40, 50);
    for command in [
        GovernorCommand::Focus {
            weights: [10, 20, 30, 40],
        },
        GovernorCommand::FoundTown { near: tile },
        GovernorCommand::TrainSteward { at: tile },
        GovernorCommand::Release,
    ] {
        let message = order(command);
        let bytes = encode_client(&message).unwrap();
        assert_eq!(decode_client(&bytes).unwrap(), message);
    }
    for command in [
        GovernorCommand::Focus { weights: [0; 4] },
        GovernorCommand::Focus {
            weights: [101, 0, 0, 0],
        },
        GovernorCommand::FoundTown {
            near: TileCoord::new(-1, 3),
        },
    ] {
        assert!(encode_client(&order(command)).is_err());
    }
}

#[test]
fn a_governor_report_belongs_to_a_governor_and_stays_within_its_capacity() {
    let report = GovernorReport {
        province: 7,
        stewards: 6,
        vassals: 1,
        held_by_king: true,
        intent: Some(GovernorIntent::Focus([0, 100, 0, 0])),
        capacity: 6,
        towns: [
            Some(EntityId(3)),
            Some(EntityId(4)),
            None,
            None,
            None,
            None,
            None,
            None,
        ],
        castle: Some(EntityId(2)),
        income: [120, 80, 0, 10],
        stops: [
            Some(GovernorStop::QueueFull),
            Some(GovernorStop::Kept(ResourceKind::Stone)),
            None,
            None,
        ],
    };
    let mut b = GameplayBuildingState {
        id: EntityId(2),
        player: PlayerId(0),
        kind: BuildingKind::Castle,
        footprint: TileRect::from_xywh(10, 10, 4, 4),
        construction: ConstructionState::Complete,
        progress_permille: 1000,
        hp: 4800,
        max_hp: 4800,
        los: 11,
        food_remaining: None,
        production_queue: vec![],
        last_hit: None,
        age: Age::Castle,
        flags: Default::default(),
        rally_point: None,
        farm_reseeds: 0,
        upkeep: None,
        garrison: vec![GarrisonUnitState {
            id: EntityId(99),
            kind: UnitKind::Governor,
            hp: 75,
            max_hp: 75,
            steward: None,
            vassal: None,
            governor: Some(report),
        }],
        bridge_span: None,
    };
    let msg = |b: &GameplayBuildingState| ServerMessage::Snapshot {
        revision: 1,
        tick: Tick(0),
        units: vec![],
        buildings: vec![b.clone()],
        players: vec![],
    };
    assert!(encode_server(&msg(&b)).is_ok());
    b.garrison[0].governor.as_mut().unwrap().stewards = 9;
    assert!(
        encode_server(&msg(&b)).is_ok(),
        "hand-trained extras are reported, not dropped"
    );
    let large = b.garrison[0].governor.as_mut().unwrap();
    large.capacity = 12;
    large.vassals = 6;
    let message = msg(&b);
    assert_eq!(
        decode_server(&encode_server(&message).unwrap()).unwrap(),
        message
    );
    b.garrison[0].governor.as_mut().unwrap().capacity = 13;
    assert!(
        encode_server(&msg(&b)).is_err(),
        "no atlas province can hold thirteen districts"
    );
    b.garrison[0].governor.as_mut().unwrap().capacity = 6;
    b.garrison[0].kind = UnitKind::Steward;
    assert!(encode_server(&msg(&b)).is_err());
}
