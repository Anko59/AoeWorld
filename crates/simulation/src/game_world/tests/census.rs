use super::*;
use std::sync::Arc;

#[test]
fn census_updates_birth_death_and_removal_without_rescanning() {
    let mut w = world();
    let empty = w.unit_census();
    let id = w
        .spawn_kind(
            PlayerId(0),
            UnitKind::Militia,
            WorldPosition::new(20_000, 20_000),
        )
        .unwrap();
    let live = w.unit_census();
    assert!(!Arc::ptr_eq(&empty, &live));
    assert_eq!(live[&PlayerId(0)][UnitKind::Militia as usize], 1);
    let hash = w.canonical_hash();
    assert!(Arc::ptr_eq(&live, &w.unit_census()));
    assert_eq!(hash, w.canonical_hash());
    w.kill_unit(w.lookup[&id]);
    let dead = w.unit_census();
    assert!(!Arc::ptr_eq(&live, &dead));
    assert!(dead.get(&PlayerId(0)).is_none());
    w.remove_unit(id);
    assert_eq!(*w.unit_census(), *dead);
    assert_eq!(w.unit_census_rebuilds(), 1);
}
