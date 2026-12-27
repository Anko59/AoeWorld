//! When a visit leaves work for one that comes soon.
use super::*;

/// Whether a visit that gave these orders and knows of more work comes back
/// soon; each says whether the game carried it out.
fn comes_back(orders: &[(Errand, bool)]) -> bool {
    let (mut budget, mut work) = (Budget::default(), StewardWork::default());
    for &(errand, accepted) in orders {
        budget.order(&mut work, errand, accepted);
    }
    budget.support_wanted();
    budget.unfinished
}

/// One refused order used to leave the men who waited to the next audit, half
/// a minute later, though the other order was carried out.
#[test]
fn a_visit_that_got_something_done_comes_back_for_the_rest() {
    use Errand::{Construct, Farm, Other};
    assert!(comes_back(&[(Construct, true), (Farm, false)]));
    assert!(comes_back(&[(Farm, false), (Construct, true)]));
    assert!(comes_back(&[(Other, true), (Farm, true)]));
}

#[test]
fn a_visit_whose_orders_were_all_refused_waits_for_its_turn() {
    use Errand::{Build, Farm};
    assert!(!comes_back(&[(Farm, false), (Build, false)]));
    assert!(!comes_back(&[(Farm, false), (Farm, false), (Build, false)]));
}

/// It could still give an order: nothing is left for want of one.
#[test]
fn a_visit_with_an_order_to_spare_leaves_nothing() {
    assert!(!comes_back(&[]));
    assert!(!comes_back(&[(Errand::Construct, true)]));
    // The next foundation waits for the one it laid, not for the clock.
    assert!(!comes_back(&[(Errand::Build, true)]));
}

/// The first of them that can be paid is reason enough to come.
#[test]
fn a_visit_remembers_the_cheapest_building_it_could_not_pay() {
    let mut budget = Budget::default();
    assert_eq!(budget.wood_for, None);
    budget.lacks_wood(100);
    budget.lacks_wood(25);
    budget.lacks_wood(60);
    assert_eq!(budget.wood_for, Some(25));
}
