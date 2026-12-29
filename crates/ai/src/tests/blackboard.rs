//! The blackboard: counters, cooldowns and the defaults the managers rely on.
use crate::blackboard::Blackboard;

#[test]
fn a_full_cooldown_table_drops_expired_entries_so_it_stays_bounded() {
    let mut board = Blackboard::default();
    for i in 0..2048 {
        board.cooldowns.insert(format!("old:{i}"), 5);
    }
    board.cooldowns.insert("live".to_string(), 500);
    board.cool("new", 100, 10);
    assert_eq!(
        board.cooldowns.len(),
        2,
        "only the live and the new entry stay"
    );
    assert!(board.cooling("live", 100) && board.cooling("new", 100));
}

#[test]
fn a_civilisation_kind_that_may_explore_is_still_an_army() {
    use crate::view::early_rider;
    use aoe_sdk::UnitKind;
    let eagle = UnitKind::from_imported_land(0).unwrap();
    assert!(!early_rider(eagle, true));
    assert!(early_rider(UnitKind::Scout, true));
    assert!(!early_rider(UnitKind::Spearman, false));
}
