use super::*;

#[test]
fn bucket_owner_follows_insertion_swap_and_transfer() {
    let mut lookup = UnitIndex::new();
    let (a, b) = (EntityId(9), EntityId(1107));
    let (p, q) = (PlayerId(1), PlayerId(2));
    lookup.insert(a, 0, p);
    lookup.insert(b, 1, q);
    assert_eq!(lookup.bucket_owner(a), p);
    assert_eq!(lookup.remove(&a), Some(0));
    lookup.insert(b, 0, q);
    lookup.insert(a, 1, q);
    assert_eq!(lookup.bucket_owner(a), q);
    assert_eq!(lookup.bucket_owner(b), q);
    assert_eq!(lookup[&b], 0);
    assert_eq!(lookup[&a], 1);
}

#[test]
fn extending_owner_lists_matches_a_set_through_repeated_and_overlapping_batches() {
    let mut list = IdList::new();
    let mut set = std::collections::BTreeSet::new();
    for (count, stride, start) in [
        (256, 2, 0),
        (0, 0, 0),
        (1, 0, 0),
        (8, 7, 42),
        (32, 1, 700),
        (37, 0, 70),
        (65, 1, 5),
        (200, 17, 0),
    ] {
        let ids: Vec<_> = (0..count)
            .map(|i| EntityId((start + i * stride) % 991))
            .collect();
        set.extend(ids.iter().copied());
        list.extend(&ids);
        assert!(list.iter().eq(&set));
        list.extend(ids.into_iter().rev().filter(|_| true));
        assert!(list.iter().eq(&set));
    }
}
