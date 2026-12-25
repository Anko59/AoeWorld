//! War camps on the wire: the orders that keep one, and the list sent back.
use aoe_core::{Camp, CampSite, Camps, MAX_CAMP_SITES, MAX_CAMPS, TileCoord};
use aoe_protocol::{
    BuildingKind, GameplayClientMessage as Client, GameplayServerMessage as Server,
    decode_gameplay_client, decode_gameplay_server, encode_gameplay_client, encode_gameplay_server,
};

fn front() -> Camp {
    Camp {
        name: "Front".into(),
        sites: vec![CampSite {
            kind: BuildingKind::Barracks as u8,
            at: TileCoord::new(-3, 2),
            turned: false,
        }],
    }
}

#[test]
fn camp_and_gate_orders_pin_the_current_wire() {
    let row = [5, 70, 114, 111, 110, 116, 1, 6, 5, 4, 0];
    let keep = Client::CampOrder {
        sequence: 7,
        index: 1,
        camp: Some(front()),
    };
    let away = Client::CampOrder {
        sequence: 8,
        index: 1,
        camp: None,
    };
    let gate = Client::BuildGateOrder {
        sequence: 9,
        builder_ids: vec![],
        kind: BuildingKind::StoneGate,
        origin: TileCoord::new(3, 4),
        vertical: true,
        queued: false,
    };
    let gate_code = BuildingKind::StoneGate as u8;
    for (message, bytes) in [
        (keep, [&[62, 7, 1, 1][..], &row].concat()),
        (away, vec![62, 8, 1, 0]),
        (gate, vec![63, 9, 0, gate_code, 6, 8, 1, 0]),
    ] {
        assert_eq!(encode_gameplay_client(&message).unwrap(), bytes);
        assert_eq!(decode_gameplay_client(&bytes).unwrap(), message);
    }
    let camps = Server::Camps(Camps(vec![front()]));
    let bytes = [&[20, 1][..], &row].concat();
    assert_eq!(encode_gameplay_server(&camps).unwrap(), bytes);
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), camps);
}

#[test]
fn oversized_or_unreadable_camps_are_refused_while_decoding() {
    let order = |camp| {
        let message = Client::CampOrder {
            sequence: 1,
            index: 0,
            camp: Some(camp),
        };
        decode_gameplay_client(&postcard::to_allocvec(&message).unwrap()).is_ok()
    };
    assert!(order(front()));
    let mut large = front();
    large.sites = vec![large.sites[0]; MAX_CAMP_SITES + 1];
    assert!(!order(large));
    let mut unnamed = front();
    unnamed.name.clear();
    assert!(!order(unnamed));
    let many = Server::Camps(Camps(vec![front(); MAX_CAMPS + 1]));
    assert!(decode_gameplay_server(&postcard::to_allocvec(&many).unwrap()).is_err());
}
