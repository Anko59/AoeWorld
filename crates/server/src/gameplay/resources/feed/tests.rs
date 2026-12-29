use super::*;
#[test]
fn reconnect_snapshots_over_65536_nodes_keep_each_encoded_frame_bounded() {
    use aoe_protocol::{
        MAX_RESOURCE_CACHE, MAX_RESOURCE_CHANGES, decode_gameplay_server, encode_gameplay_server,
    };
    assert_eq!(MAX_RESOURCE_CACHE, aoe_map::MAX_RESOURCE_OVERLAY_CHANGES);
    // Exercise both the first failing count and the complete supported overlay.
    for count in [MAX_RESOURCE_CHANGES + 1, MAX_RESOURCE_CACHE] {
        let source = ResourceState {
            subscription_revision: 7,
            from_revision: None,
            revision: count as u64,
            changes: (0..count)
                .map(|id| ResourceAmount {
                    id: id as u64 * 2,
                    remaining: 0,
                })
                .collect(),
            snapshot_page: None,
        };
        let frames = snapshot_frames(source.clone());
        let mut assembled = Vec::new();
        for state in frames {
            assert_eq!(
                state.snapshot_page,
                Some((assembled.len() as u32, count as u32))
            );
            assert!(state.changes.len() <= MAX_RESOURCE_CHANGES);
            let message = GameplayServerMessage::ResourceState(state.clone());
            let bytes = encode_gameplay_server(&message).expect("bounded snapshot page");
            assert_eq!(decode_gameplay_server(&bytes).unwrap(), message);
            assembled.extend(state.changes);
        }
        assert_eq!(assembled, source.changes);
    }
}
