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
