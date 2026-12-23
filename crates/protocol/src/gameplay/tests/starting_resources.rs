use super::*;
use crate::{GameplayServerMessage, decode_gameplay_server, encode_gameplay_server};

#[test]
fn starting_tree_family_is_bounded_and_survives_the_wire() {
    for family in (1..=4_u64).chain(7..=22) {
        let id = (family << 40) | (1 << 38) | (1 << 37) | (13 << 19) | (12 << 1);
        let message = GameplayServerMessage::ResourceState(ResourceState {
            snapshot_page: None,
            subscription_revision: 1,
            from_revision: None,
            revision: 0,
            changes: vec![ResourceAmount { id, remaining: 100 }],
        });
        let bytes = encode_gameplay_server(&message).expect("tree family");
        assert_eq!(decode_gameplay_server(&bytes).unwrap(), message);
        if family == 4 {
            assert_eq!(
                bytes,
                [5, 1, 0, 0, 1, 152, 128, 160, 131, 128, 140, 1, 100, 0]
            );
        }
        for bad_id in [
            id | 1,
            id | (1 << 45),
            id & ((1 << 40) - 1),
            (id & ((1 << 40) - 1)) | (5 << 40),
            (id & ((1 << 40) - 1)) | (6 << 40),
            (id & ((1 << 40) - 1)) | (23 << 40),
        ] {
            let GameplayServerMessage::ResourceState(mut state) = message.clone() else {
                unreachable!()
            };
            state.changes[0].id = bad_id;
            assert!(!state.valid(), "invalid identity {bad_id}");
        }
    }
}

#[test]
fn only_a_snapshot_starts_and_completes_the_list_of_changes() {
    let state = |from_revision, snapshot_page| ResourceState {
        subscription_revision: 1,
        from_revision,
        revision: 2,
        changes: vec![ResourceAmount {
            id: 2,
            remaining: 0,
        }],
        snapshot_page,
    };
    assert_eq!(state(None, None).snapshot_ends(), [true, true]);
    assert_eq!(state(Some(1), None).snapshot_ends(), [false, false]);
    assert_eq!(state(None, Some((0, 3))).snapshot_ends(), [true, false]);
    assert_eq!(state(None, Some((1, 3))).snapshot_ends(), [false, false]);
    assert_eq!(state(None, Some((2, 3))).snapshot_ends(), [false, true]);
}
