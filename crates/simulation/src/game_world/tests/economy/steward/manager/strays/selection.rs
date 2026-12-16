use super::*;

#[test]
fn pending_detour_defers_both_transfer_selectors() {
    for posted in [false, true] {
        let (mut w, near, far) = detour_world();
        let at = WorldPosition::from_tile_center(TileCoord::new(416, 512)).unwrap();
        let offers = [(near, 1), (far, 1)].into();
        let pick = |w: &GameWorld| {
            w.steward_with_room(
                PlayerId(0),
                EntityId(u32::MAX),
                at,
                &Default::default(),
                posted.then_some(&offers),
            )
        };
        assert_eq!(pick(&w), None);
        let result = (0..32).find_map(|_| {
            w.advance();
            pick(&w)
        });
        assert_eq!(result.map(|(id, _)| id), Some(near));
    }
}
