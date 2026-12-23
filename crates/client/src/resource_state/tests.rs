use super::*;
#[test]
fn snapshot_delta_reconnect_and_out_of_order_updates_are_atomic() {
    let mut cache = ResourceStateCache::default();
    assert!(!cache.visible(0));
    assert!(cache.apply(ResourceState {
        snapshot_page: None,
        subscription_revision: 1,
        from_revision: None,
        revision: 1,
        changes: vec![ResourceAmount {
            id: 0,
            remaining: 1
        }]
    }));
    assert!(cache.visible(0));
    assert!(cache.apply(ResourceState {
        snapshot_page: None,
        subscription_revision: 1,
        from_revision: Some(1),
        revision: 2,
        changes: vec![ResourceAmount {
            id: 0,
            remaining: 0
        }]
    }));
    assert!(!cache.visible(0));
    assert!(!cache.apply(ResourceState {
        snapshot_page: None,
        subscription_revision: 1,
        from_revision: Some(1),
        revision: 3,
        changes: vec![ResourceAmount {
            id: 0,
            remaining: 10
        }]
    }));
    assert!(!cache.visible(0));
    assert!(!cache.apply(ResourceState {
        snapshot_page: None,
        subscription_revision: 1,
        from_revision: Some(2),
        revision: 3,
        changes: Vec::new(),
    }));
    assert_eq!(cache.revision, Some(2));
    assert!(!cache.visible(0));
    assert!(cache.apply(ResourceState {
        snapshot_page: None,
        subscription_revision: 1,
        from_revision: Some(2),
        revision: 3,
        changes: vec![ResourceAmount {
            id: 0,
            remaining: 1
        }],
    }));
    assert_eq!(cache.revision, Some(3));
    assert_eq!(cache.tree_stage(0, 1, 0.0), TreeStage::Full);
    cache.clear();
    assert!(!cache.visible(2));
    assert!(cache.apply(ResourceState {
        snapshot_page: None,
        subscription_revision: 2,
        from_revision: None,
        revision: 2,
        changes: vec![ResourceAmount {
            id: 0,
            remaining: 0
        }]
    }));
    assert!(!cache.visible(0));
    assert!(cache.visible(2));
}
#[test]
fn merged_amounts_stay_sorted_and_overflow_preserves_existing_state() {
    let mut cache = ResourceStateCache::default();
    assert!(cache.apply(ResourceState {
        snapshot_page: None,
        subscription_revision: 1,
        from_revision: None,
        revision: 2,
        changes: vec![
            ResourceAmount {
                id: 2,
                remaining: 5
            },
            ResourceAmount {
                id: 6,
                remaining: 0
            }
        ]
    }));
    assert!(cache.apply(ResourceState {
        snapshot_page: None,
        subscription_revision: 1,
        from_revision: Some(2),
        revision: 5,
        changes: vec![
            ResourceAmount {
                id: 0,
                remaining: 0
            },
            ResourceAmount {
                id: 2,
                remaining: 0
            },
            ResourceAmount {
                id: 4,
                remaining: 1
            }
        ]
    }));
    assert_eq!(
        cache
            .amounts
            .iter()
            .map(|value| value.id)
            .collect::<Vec<_>>(),
        [0, 2, 4, 6]
    );
    assert!(!cache.visible(2));
    assert!(cache.visible(4));
    assert!(
        cache.apply(ResourceState {
            snapshot_page: None,
            subscription_revision: 1,
            from_revision: None,
            revision: MAX_RESOURCE_CHANGES as u64,
            changes: (0..MAX_RESOURCE_CHANGES)
                .map(|id| ResourceAmount {
                    id: id as u64 * 2,
                    remaining: 0
                })
                .collect()
        })
    );
    assert!(cache.apply(ResourceState {
        snapshot_page: None,
        subscription_revision: 1,
        from_revision: Some(MAX_RESOURCE_CHANGES as u64),
        revision: MAX_RESOURCE_CHANGES as u64 + 1,
        changes: vec![ResourceAmount {
            id: MAX_RESOURCE_CHANGES as u64 * 2,
            remaining: 0
        }]
    }));
    assert_eq!(cache.revision, Some(MAX_RESOURCE_CHANGES as u64 + 1));
    assert_eq!(cache.amounts.len(), MAX_RESOURCE_CHANGES + 1);
}

#[test]
fn deltas_leave_every_node_with_its_last_amount() {
    let mut cache = ResourceStateCache::default();
    let mut model = std::collections::BTreeMap::new();
    let mut seed = 7_u64;
    for revision in 0..60_u64 {
        // Up to five nodes, known or new, before, between and after the others.
        let mut changes = std::collections::BTreeMap::new();
        let several = if revision == 0 { 0 } else { 1 + revision % 6 };
        for _ in 0..several {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            changes.insert((seed >> 33) % 90 * 2, (seed >> 50) as u16 % 100);
        }
        // Natural nodes on record never outnumber the revisions.
        let revision = revision * 5;
        model.extend(&changes);
        assert!(
            cache.apply(ResourceState {
                snapshot_page: None,
                subscription_revision: 1,
                from_revision: revision.checked_sub(5),
                revision,
                changes: changes
                    .into_iter()
                    .map(|(id, remaining)| ResourceAmount { id, remaining })
                    .collect(),
            })
        );
        let known: Vec<_> = cache.amounts.iter().map(|a| (a.id, a.remaining)).collect();
        let expected: Vec<_> = model.iter().map(|(&id, &left)| (id, left)).collect();
        assert_eq!(known, expected);
    }
    assert!(model.len() > 50);
}
