//! A farm search that fails only because something stands on the one legal slot must not
//! close the search until the domain changes (#2413): the Steward remembers a failed search
//! (`farms_full`) only when every slot was refused for a lasting reason.
use crate::game_world::economy::FarmSite;

#[test]
fn a_slot_a_unit_stands_on_or_a_spent_budget_leaves_the_search_open() {
    assert!(FarmSite::Never.closes_search());
    assert!(!FarmSite::Later.closes_search());
    assert!(!FarmSite::Placed.closes_search());
}
