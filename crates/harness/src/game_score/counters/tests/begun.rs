use crate::game_score::counters::Begun;
use aoe_simulation::BuildingKind::{Farm, House, Mill};
use std::collections::BTreeMap;

#[test]
fn a_building_counts_once_under_its_kind_and_those_standing_at_the_start_never() {
    let mut begun = Begun::after([3, 9].into_iter());
    // The world gives them in any order.
    begun.see(
        [
            (3, Some(House)),
            (12, Some(Farm)),
            (9, Some(Mill)),
            (11, Some(Farm)),
            (13, None),
        ]
        .into_iter(),
    );
    begun.see([(12, Some(Farm)), (13, Some(Mill)), (14, Some(House))].into_iter());
    let named: BTreeMap<_, _> = begun.counters().collect();
    assert_eq!(named["buildings_begun_farm"], 2);
    assert_eq!(named["buildings_begun_house"], 1);
    assert_eq!(named["buildings_begun_mill"], 0, "a kind nobody built");
    assert_eq!(begun.total(), 3);
}
