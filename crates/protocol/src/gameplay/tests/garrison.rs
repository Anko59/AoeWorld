// Combined wire appends bridges before shelter commands, then navy and formations.
use super::*;

#[test]
fn garrison_and_selective_or_all_ungarrison_have_current_golden_wire() {
    for (order, golden) in [
        (
            ClientMessage::GarrisonOrder {
                sequence: 3,
                entity_id: EntityId(7),
                building_id: EntityId(9),
            },
            vec![25, 3, 7, 9],
        ),
        (
            ClientMessage::UngarrisonOrder {
                sequence: 4,
                building_id: EntityId(9),
                entity_id: None,
            },
            vec![26, 4, 9, 0],
        ),
        (
            ClientMessage::UngarrisonOrder {
                sequence: 5,
                building_id: EntityId(9),
                entity_id: Some(EntityId(7)),
            },
            vec![26, 5, 9, 1, 7],
        ),
        (
            ClientMessage::BackToWorkOrder {
                sequence: 6,
                building_id: EntityId(9),
            },
            vec![38, 6, 9],
        ),
        (
            ClientMessage::TownBellOrder {
                sequence: 7,
                building_id: EntityId(9),
            },
            vec![39, 7, 9],
        ),
    ] {
        let bytes = encode_client(&order).unwrap();
        assert_eq!(bytes, golden);
        assert_eq!(decode_client(&bytes).unwrap(), order);
    }
    let ack = ServerMessage::CommandAck {
        sequence: 3,
        result: CommandResult::RejectedGarrisonFull,
        applied_tick: Tick(4),
    };
    assert_eq!(encode_server(&ack).unwrap(), [3, 3, 33, 4]);
}

fn commander() -> UnitState {
    UnitState {
        id: EntityId(2),
        player: PlayerId(0),
        position: WorldPosition::new(1024, 2048),
        moving: false,
        planning: false,
        facing: 0,
        kind: UnitKind::Captain,
        task: UnitTask::Idle,
        carried: None,
        gathering: None,
        hp: 75,
        max_hp: 75,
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
        home_castle: Some(EntityId(9)),
        managed_by: None,
        commanded_by: None,
        command: Default::default(),
        stance: Default::default(),
    }
}

#[test]
fn captain_summary_and_command_tags_are_bounded_owner_only_state() {
    let mut u = commander();
    u.command = crate::CommandStatus::Captain(crate::CaptainStatus {
        army_size: 200,
        state: crate::CaptainState::Fighting,
        training: true,
        queued: 3,
        mix: [35, 30, 20, 10, 5],
        counts: [200, 0, 0, 0, 0],
        companies: std::array::from_fn(|n| {
            (n < 10).then_some(crate::CompanyStatus {
                leader: EntityId(100 + n as u32),
                kind: crate::CompanyKind::Infantry,
                size: 20,
                state: crate::CaptainState::Fighting,
            })
        }),
        crossing: None,
    });
    assert_eq!(u.for_viewer(PlayerId(0)), u);
    let foreign = u.for_viewer(PlayerId(1));
    assert_eq!(foreign.command, crate::CommandStatus::None);
    assert_eq!(foreign.commanded_by, None);
    assert_eq!(foreign.home_castle, None);
    let message = |u| ServerMessage::Snapshot {
        revision: 1,
        tick: Tick(1),
        units: vec![u],
        players: vec![],
        buildings: vec![],
    };
    let bytes = encode_server(&message(u)).unwrap();
    let valid = u.command;
    let army = u.captain_mut().unwrap();
    army.companies[10] = Some(crate::CompanyStatus {
        leader: EntityId(110),
        kind: crate::CompanyKind::Engineers,
        size: 1,
        state: crate::CaptainState::Idle,
    });
    army.army_size = 201;
    assert_eq!(army.soldiers(), 200);
    assert!(encode_server(&message(u)).is_ok());
    // Still below the overall bound, but a second Engineer is invalid.
    let army = u.captain_mut().unwrap();
    army.companies[0].as_mut().unwrap().size = 19;
    army.counts[0] = 199;
    army.companies[10].as_mut().unwrap().size = 2;
    assert!(encode_server(&message(u)).is_err());
    u.command = valid;
    u.captain_mut().unwrap().companies[0].as_mut().unwrap().size = 21;
    assert!(
        encode_server(&message(u)).is_err(),
        "bounded typed capacity"
    );
    u.command = valid;
    u.captain_mut().unwrap().companies[1] = u.captain().unwrap().companies[0];
    assert!(encode_server(&message(u)).is_err(), "distinct leaders");
    u.command = valid;
    u.captain_mut().unwrap().companies[0] = None;
    assert!(
        encode_server(&message(u)).is_err(),
        "the roster accounts for every soldier"
    );
    u.command = valid;
    // Current wire: state, training, queue, mix, counts, offices and native action.
    let roster: Vec<u8> = (100..110).flat_map(|id| [1, id, 0, 20, 2]).collect();
    let mut tail = vec![0, 1, 200, 1, 2, 1, 3, 35, 30, 20, 10, 5, 200, 1, 0, 0, 0, 0];
    tail.extend_from_slice(&roster);
    tail.extend_from_slice(&[0, 0, 0, 0, 0]);
    assert_eq!(&bytes[bytes.len() - tail.len()..], tail);
    assert_eq!(decode_server(&bytes).unwrap(), message(u));
    u.captain_mut().unwrap().state = crate::CaptainState::Idle;
    let idle = encode_server(&message(u)).unwrap();
    tail[4] = 0;
    assert_eq!(&idle[idle.len() - tail.len()..], tail);
    assert_eq!(decode_server(&idle).unwrap(), message(u));
    u.captain_mut().unwrap().army_size = 201;
    assert!(encode_server(&message(u)).is_err());
    u.command = crate::CommandStatus::None;
    u.home_castle = None;
    u.kind = UnitKind::Steward;
    u.commanded_by = Some(EntityId(88));
    assert!(
        encode_server(&message(u)).is_err(),
        "a Steward cannot be a member of a Captain's army"
    );
    u.kind = UnitKind::Knight;
    u.commanded_by = Some(EntityId(88));
    assert!(encode_server(&message(u)).is_ok());
    assert_eq!(u.for_viewer(PlayerId(1)).commanded_by, None);
    u.commanded_by = Some(u.id);
    assert!(encode_server(&message(u)).is_err());
}

#[test]
fn general_roster_is_private_bounded_and_unambiguous() {
    use aoe_core::{ArmyState, GeneralArmy, GeneralOrder, GeneralStatus};
    let mut u = commander();
    u.home_castle = None;
    u.kind = UnitKind::General;
    let mut g = GeneralStatus {
        order: Some(GeneralOrder::Defeat(PlayerId(7))),
        wanted: 3,
        queued: 2,
        released: 0,
        armies: [None; 10],
    };
    g.armies[0] = Some(GeneralArmy {
        captain: EntityId(3),
        soldiers: 42,
        state: ArmyState::Marching,
        engineer: true,
    });
    let message = |status| {
        let mut actor = u;
        actor.command = crate::CommandStatus::General(status);
        ServerMessage::Snapshot {
            revision: 1,
            tick: Tick(1),
            units: vec![actor],
            players: vec![],
            buildings: vec![],
        }
    };
    let bytes = encode_server(&message(g)).unwrap();
    assert_eq!(decode_server(&bytes).unwrap(), message(g));
    let mut tail = vec![2, 1, 1, 7, 3, 2, 0, 1, 3, 42, 1, 1];
    tail.extend([0; 12]);
    assert!(bytes.ends_with(&tail));
    let ServerMessage::Snapshot { units, .. } = message(g) else {
        unreachable!()
    };
    assert_eq!(units[0].for_viewer(PlayerId(0)).general(), Some(g));
    assert_eq!(units[0].for_viewer(PlayerId(7)).general(), None);
    let invalid = |bad| assert!(encode_server(&message(bad)).is_err());
    invalid(GeneralStatus { queued: 10, ..g });
    invalid(GeneralStatus { released: 8, ..g });
    invalid(GeneralStatus { wanted: 1, ..g });
    invalid(GeneralStatus {
        order: Some(GeneralOrder::Defeat(PlayerId(0))),
        ..g
    });
    invalid(GeneralStatus {
        order: Some(GeneralOrder::Form {
            captains: 4,
            gather: u.position,
        }),
        ..g
    });
    g.queued = 0;
    g.armies[1] = g.armies[0];
    invalid(g);
    g.armies[0] = None;
    invalid(g);
}
