use aoe_core::{PlayerId, Tick};
use aoe_protocol::*;
#[test]
fn boundaries_have_an_independent_appended_wire_and_are_bounded() {
    let mut message = GameplayServerMessage::Holdings {
        revision: 1,
        tick: Tick(20),
        shapes: vec![HoldingSpan {
            player: PlayerId(3),
            y: 5,
            x0: 7,
            x1: 9,
        }],
        cell: 1,
    };
    let bytes = encode_gameplay_server(&message).unwrap();
    assert_eq!(bytes, [11, 1, 20, 1, 3, 10, 14, 18, 1]);
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), message);
    if let GameplayServerMessage::Holdings { shapes, .. } = &mut message {
        shapes[0].x1 = 7;
    }
    assert!(encode_gameplay_server(&message).is_err());
    assert!(decode_gameplay_server(&postcard::to_allocvec(&message).unwrap()).is_err());
    if let GameplayServerMessage::Holdings { shapes, .. } = &mut message {
        *shapes = vec![
            HoldingSpan {
                player: PlayerId(0),
                y: 0,
                x0: 0,
                x1: 1
            };
            MAX_HOLDING_SPANS + 1
        ];
    }
    assert!(encode_gameplay_server(&message).is_err());
    assert!(decode_gameplay_server(&postcard::to_allocvec(&message).unwrap()).is_err());
}

#[test]
fn minimap_wire_is_bounded_and_canonical() {
    let mut message = GameplayServerMessage::Minimap {
        units: vec![(1, PlayerId(3), 70000)],
        buildings: vec![(65535, PlayerId(1), 1)],
        forces: vec![(1, PlayerId(3), UnitKind::Villager, 2)],
    };
    let bytes = encode_gameplay_server(&message).unwrap();
    assert_eq!(
        bytes,
        [
            17, 1, 1, 3, 240, 162, 4, 1, 255, 255, 3, 1, 1, 1, 1, 3, 0, 2
        ]
    );
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), message);
    for size in [2, 65537] {
        if let GameplayServerMessage::Minimap { units, .. } = &mut message {
            units.resize(size, units[0]);
        }
        assert!(encode_gameplay_server(&message).is_err());
        assert!(decode_gameplay_server(&postcard::to_allocvec(&message).unwrap()).is_err());
    }
}

#[test]
fn minimap_layers_are_ordered_by_cell_then_owner() {
    let report = |units: [u16; 2], buildings: [u16; 2]| GameplayServerMessage::Minimap {
        units: units.map(|p| (7, PlayerId(p), 3)).to_vec(),
        buildings: buildings.map(|p| (7, PlayerId(p), 3)).to_vec(),
        forces: vec![],
    };
    let valid = [0, 1];
    let message = report(valid, valid);
    let bytes = encode_gameplay_server(&message).unwrap();
    assert_eq!(bytes, [17, 2, 7, 0, 3, 7, 1, 3, 2, 7, 0, 3, 7, 1, 3, 0]);
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), message);
    for bad in [[1, 0], [1, 1]] {
        for invalid in [report(bad, valid), report(valid, bad)] {
            assert!(encode_gameplay_server(&invalid).is_err());
            assert!(decode_gameplay_server(&postcard::to_allocvec(&invalid).unwrap()).is_err());
        }
    }
}

#[test]
fn a_boundary_grid_cell_of_zero_tiles_is_refused() {
    let message = GameplayServerMessage::Holdings {
        revision: 1,
        tick: Tick(20),
        shapes: vec![],
        cell: 0,
    };
    assert!(encode_gameplay_server(&message).is_err());
}
