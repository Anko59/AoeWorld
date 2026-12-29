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

#[test]
fn overlapping_plans_release_only_the_owners_reservation() {
    let mut w = world();
    let tile = TileCoord::new(54, 60);
    let later = house(&mut w, 1, 54, 60, false);
    let earlier = house(&mut w, 0, 54, 60, false);
    rebuild(&mut w, true);
    assert_eq!(w.planned_at(PlayerId(0), tile), Some(earlier));
    assert_eq!(w.planned_at(PlayerId(1), tile), Some(later));
    let rect = aoe_core::TileRect::from_xywh(54, 60, 2, 2);
    w.remove_foundation_reservation(earlier, PlayerId(0), rect, None);
    assert_eq!(w.planned_at(PlayerId(0), tile), None);
    assert_eq!(w.planned_at(PlayerId(1), tile), Some(later));
    assert!(w.tile_has_building_or_foundation(tile));
    w.remove_foundation_reservation(later, PlayerId(1), rect, None);
    assert!(!w.tile_has_building_or_foundation(tile));
}

#[test]
fn harvest_updates_only_players_with_sight_of_that_tile() {
    let mut w = world();
    let near = PlayerId(0);
    let far = PlayerId(1);
    let tile = TileCoord::new(64, 64);
    let id = (64_u64 << 19) | (64 << 1);
    w.spawn_villager(near, at(63, 64)).unwrap();
    w.spawn_villager(far, at(90, 90)).unwrap();
    for amount in [17, 0] {
        assert_eq!(w.visibility(near, tile), TileVisibility::Visible);
        assert_ne!(w.visibility(far, tile), TileVisibility::Visible);
        w.record_observed_resource(id, amount);
        assert_eq!(w.known_resource_amounts(near), vec![(id, amount)]);
        assert!(w.known_resource_amounts(far).is_empty());
        rebuild(&mut w, true);
    }
}
