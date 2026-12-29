//! Turning fog on (a fog cycle, every restore) asks no player that sees
//! nothing about a building, and applies the observers' discs through the
//! vision batch in slices. Both leave exactly what asking everyone and
//! applying every disc alone left.
mod scene;
use crate::{GameWorld, TileVisibility};
use aoe_core::{PlayerId, TileCoord};
use scene::{at, house, watchers, world};
use std::collections::BTreeSet;

/// A rebuild with live sight, or the one of a whole fog cycle.
fn rebuild(w: &mut GameWorld, cycle: bool) {
    if cycle {
        w.set_fog_disabled(true);
        w.set_fog_disabled(false);
    } else {
        w.rebuild_building_sight_index();
    }
}

#[test]
fn private_foundations_stay_private_through_a_rebuild_and_a_fog_cycle() {
    let (owner, enemy) = (PlayerId(0), PlayerId(1));
    let mut w = world();
    w.spawn_unit(enemy, at(60, 64)).unwrap();
    let site = house(&mut w, 0, 62, 64, false);
    let tile = TileCoord::new(62, 64);
    for cycle in [false, true] {
        rebuild(&mut w, cycle);
        assert_eq!(w.visibility(enemy, tile), TileVisibility::Visible);
        assert_eq!(watchers(&w)[&site], BTreeSet::from([owner]));
        assert_eq!(w.building_at(tile), None);
        assert_eq!(w.building_at_for(enemy, tile), None);
        assert_eq!(w.building_at_for(owner, tile), Some(site));
        assert_eq!(w.vision.private_foundations.len(), 4);
        assert!(w.known_buildings(enemy).is_empty());
    }
    // Work makes it public: the enemy who sees the site watches at once.
    w.start_foundation(site).unwrap();
    assert_eq!(watchers(&w)[&site], BTreeSet::from([owner, enemy]));
    assert_eq!(w.building_at(tile), Some(site));
}
