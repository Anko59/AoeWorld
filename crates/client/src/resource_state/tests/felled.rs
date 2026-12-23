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
        felled: vec![5, 2, 3, 7],
        standing: vec![],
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
        standing: vec![],
    };
    assert_eq!(cache.felled_change(), Some(discovered));
    assert!(cache.apply(state(Some(5), 6, &[(id(5, 2), 100), (id(6, 2), 0)])));
    let next = FelledChange {
        felled: vec![6, 2],
        standing: vec![5, 2],
    };
    assert_eq!(cache.felled_change(), Some(next));
    cache.clear();
    let gone = FelledChange {
        felled: vec![],
        standing: vec![6, 2, 3, 7, 4, 8],
    };
    assert_eq!(cache.felled_change(), Some(gone));
}
