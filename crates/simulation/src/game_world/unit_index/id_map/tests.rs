use super::{HIGH, IdMap};
use aoe_core::EntityId;

#[test]
fn parallel_filter_preserves_id_order_across_empty_pages_and_herd_animals() {
    let mut map = IdMap::new();
    for n in (0..4096_u32).rev() {
        let id = EntityId(if n % 17 == 0 { HIGH + n } else { n * 19 });
        map.insert(id, n);
    }
    let keep = |id, &value: &u32| (value % 3 == 2).then_some((id, value));
    let expected = map
        .iter()
        .filter_map(|(&id, n)| keep(id, n))
        .collect::<Vec<_>>();
    assert_eq!(map.par_filter_map(keep), expected);
}
