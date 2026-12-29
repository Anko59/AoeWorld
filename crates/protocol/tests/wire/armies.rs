//! Orders to raise an army on the wire, and the open ones sent back.
use aoe_core::{
    ArmyLine, ArmyMix, ArmyReport, ArmyReports, ArmyWait, MAX_ARMY_KINDS, WorldPosition,
};
use aoe_protocol::{
    GameplayClientMessage as Client, GameplayServerMessage as Server, decode_gameplay_client,
    decode_gameplay_server, encode_gameplay_client, encode_gameplay_server,
};

fn report() -> ArmyReport {
    ArmyReport {
        id: 3,
        place: WorldPosition { x: 1, y: -1 },
        lines: vec![ArmyLine {
            kind: 5,
            wanted: 40,
            trained: 2,
            queued: 10,
        }],
        waits: ArmyWait::Gold,
        arrival_seconds: Some([28, 99]),
        generals: 1,
    }
}

#[test]
fn army_orders_pin_the_current_wire() {
    let raise = Client::RaiseArmyOrder {
        sequence: 7,
        place: WorldPosition { x: 1, y: -1 },
        mix: ArmyMix(vec![(5, 300), (2, 1)]),
    };
    let cancel = Client::CancelArmyOrder {
        sequence: 8,
        order: 3,
    };
    for (message, bytes) in [
        (raise, vec![64, 7, 2, 1, 2, 5, 172, 2, 2, 1]),
        (cancel, vec![65, 8, 3]),
    ] {
        assert_eq!(encode_gameplay_client(&message).unwrap(), bytes);
        assert_eq!(decode_gameplay_client(&bytes).unwrap(), message);
    }
    let armies = Server::Armies(ArmyReports(vec![report()]));
    let bytes = [21, 1, 3, 2, 1, 1, 5, 40, 2, 10, 3, 1, 28, 99, 1];
    assert_eq!(encode_gameplay_server(&armies).unwrap(), bytes);
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), armies);
}

#[test]
fn unreadable_armies_are_refused_while_decoding() {
    let raise = |mix| {
        let message = Client::RaiseArmyOrder {
            sequence: 1,
            place: WorldPosition { x: 0, y: 0 },
            mix: ArmyMix(mix),
        };
        decode_gameplay_client(&postcard::to_allocvec(&message).unwrap()).is_ok()
    };
    assert!(raise(vec![(1, u32::MAX)]));
    assert!(!raise(vec![]));
    assert!(!raise(vec![(1, 0)]));
    assert!(!raise(vec![(1, 1), (1, 1)]));
    assert!(!raise(
        (0..=MAX_ARMY_KINDS as u16).map(|kind| (kind, 1)).collect()
    ));
    let many = Server::Armies(ArmyReports(vec![report(); 200]));
    assert!(decode_gameplay_server(&postcard::to_allocvec(&many).unwrap()).is_ok());
}
