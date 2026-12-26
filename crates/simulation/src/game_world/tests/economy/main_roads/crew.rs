use super::*;

#[test]
fn road_crew_reprices_the_walk_at_each_job_and_breaks_ties_by_id() {
    let mut hands = vec![
        (false, TileCoord::new(54, 60), EntityId(3)),
        (true, TileCoord::new(48, 60), EntityId(2)),
        (false, TileCoord::new(46, 61), EntityId(1)),
        (true, TileCoord::new(50, 60), EntityId(4)),
    ];
    let order = |free: &[_], x| {
        by_walk(free, TileCoord::new(x, 60))
            .map(|(slot, id)| {
                assert_eq!(free[slot].2, id);
                id.0
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(order(&hands, 50), [4, 1, 2, 3]);
    // The nearest is cut off, so the second goes. The next group of
    // foundations is nearer the east end.
    let (slot, worker) = by_walk(&hands, TileCoord::new(50, 60))
        .find(|&(_, id)| id != EntityId(4))
        .unwrap();
    assert_eq!(worker, EntityId(1));
    hands.swap_remove(slot);
    assert_eq!(order(&hands, 54), [3, 4, 2]);
}
