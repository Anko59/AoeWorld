use super::felled::FelledChange;
use super::*;

fn id(x: u64, y: u64) -> u64 {
    y << 19 | x << 1
}

fn state(from: Option<u64>, revision: u64, changes: &[(u64, u16)]) -> ResourceState {
    ResourceState {
        snapshot_page: None,
        subscription_revision: 1,
        from_revision: from,
        revision,
        changes: changes
            .iter()
            .map(|&(id, remaining)| ResourceAmount { id, remaining })
            .collect(),
    }
}

#[test]
fn the_far_view_hears_of_each_felled_tree_once_and_of_regrowth() {
    let mut cache = ResourceStateCache::default();
    assert_eq!(cache.felled_change(), None);
    // An oak the match placed: wood of the first species.
    let placed = 1 << 40 | 1 << 38 | 1 << 37 | id(9, 9);
    let known = [(id(5, 2), 0), (id(6, 2), 40), (id(3, 7), 0), (placed, 0)];
    assert!(cache.apply(state(None, 4, &known)));
    let first = FelledChange {
        felled: vec![5, 2, 3, 7, 9, 9],
        planted: vec![9, 9],
        ..Default::default()
    };
    assert_eq!(cache.felled_change(), Some(first));
    // A camera move sends the whole list again: nothing to repaint.
    assert!(cache.apply(state(None, 5, &known)));
    assert_eq!(cache.felled_change(), None);
    // Newly seen ground tells of older clearings under the same revision.
    let wider = [(id(5, 2), 0), (id(6, 2), 40), (id(3, 7), 0), (id(4, 8), 0)];
    assert!(cache.apply(state(None, 5, &wider)));
    let discovered = FelledChange {
        felled: vec![4, 8],
        standing: vec![9, 9],
        removed: vec![9, 9],
        ..Default::default()
    };
    assert_eq!(cache.felled_change(), Some(discovered));
    assert!(cache.apply(state(Some(5), 6, &[(id(5, 2), 100), (id(6, 2), 0)])));
    let next = FelledChange {
        felled: vec![6, 2],
        standing: vec![5, 2],
        ..Default::default()
    };
    assert_eq!(cache.felled_change(), Some(next));
    cache.clear();
    let gone = FelledChange {
        standing: vec![6, 2, 3, 7, 4, 8],
        ..Default::default()
    };
    assert_eq!(cache.felled_change(), Some(gone));
}

#[test]
fn trees_the_match_placed_are_told_while_they_stand_and_other_deposits_never() {
    let placed = |x, y, kind| {
        aoe_map::ResourceNode::starting(aoe_core::TileCoord::new(x, y), kind)
            .expect("starting node")
            .id
    };
    let tree = placed(12, 30, aoe_map::ResourceKind::Wood);
    let gold = placed(14, 30, aoe_map::ResourceKind::Gold);
    let mut cache = ResourceStateCache::default();
    let mut known = [(tree, 100), (gold, 0)];
    known.sort_unstable();
    assert!(cache.apply(state(None, 1, &known)));
    let found = FelledChange {
        planted: vec![12, 30],
        ..Default::default()
    };
    assert_eq!(cache.felled_change(), Some(found));
    assert!(cache.apply(state(Some(1), 2, &[(tree, 60)])));
    assert_eq!(cache.felled_change(), None);
    assert!(cache.apply(state(Some(2), 3, &[(tree, 0)])));
    let felled = FelledChange {
        felled: vec![12, 30],
        ..Default::default()
    };
    assert_eq!(cache.felled_change(), Some(felled));
}
