use super::*;

#[test]
fn patch_blocks_expand_only_where_offices_meet() {
    let a = EntityId(0);
    let b = EntityId(u32::MAX);
    let mut block = Owners::empty(a);
    for slot in (1..CELLS).step_by(2) {
        block.put(slot, a);
    }
    assert!(matches!(block, Owners::One { .. }));
    assert!(size_of::<Owners>() <= 24);
    let old = block.clone();
    block.put(0, b);
    block.put(1, b);
    assert!(!block.remove(1));
    assert_eq!(block.get(0), Some(b));
    assert_eq!(block.get(1), None);
    assert_eq!(old.get(0), None);
    assert_eq!(old.get(1), Some(a));
    for slot in 2..CELLS {
        assert_eq!(block.get(slot), (slot % 2 == 1).then_some(a));
        assert!(!block.remove(slot));
    }
    assert!(block.remove(0));
}
