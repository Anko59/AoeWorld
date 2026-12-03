use super::*;
use std::collections::BTreeSet;

#[test]
fn repairs_beyond_the_priority_slice_get_a_dispatch_turn() {
    let mut dispatch = ConstructionDispatch::default();
    let defence = EntityId(1);
    let second_defence = EntityId(2);
    let house = EntityId(3);
    let foundation = EntityId(4);
    let ids = [defence, second_defence, house, foundation];
    dispatch.sites.extend(ids.map(|site| (site, None)));
    dispatch
        .repairs
        .queued
        .extend([(false, defence), (false, second_defence), (true, house)]);
    let mut seen = BTreeSet::new();
    for _ in 0..ids.len() {
        let (cursor, sites) = dispatch.sites_for_pass(1);
        assert!(
            sites
                .first()
                .is_some_and(|id| [defence, second_defence].contains(id))
        );
        dispatch.cursor = cursor;
        seen.extend(sites);
    }
    assert_eq!(seen, BTreeSet::from(ids));
}
