use super::*;

#[test]
fn the_site_index_follows_reassignment_and_forgets_empty_cells() {
    let mut sites = WorkSites::default();
    let worker = EntityId(7);
    let at = |x| Some(TileCoord::new(x, 12));
    let area = |x| TileRect::from_xywh(x, 0, 32, 32);
    sites.replace(worker, None, at(31));
    sites.replace(worker, at(31), at(0));
    assert_eq!(sites.near(area(0)).collect::<Vec<_>>(), [worker]);
    sites.replace(worker, at(0), at(32));
    assert_eq!(sites.near(area(0)).count(), 0);
    assert_eq!(sites.near(area(32)).collect::<Vec<_>>(), [worker]);
    sites.replace(worker, at(32), None);
    assert!(sites.0.is_empty());
}
