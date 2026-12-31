//! The places taken in a domain read the shelters within its reach, not every
//! one of the realm, and stay live as garrisons and owners change.
use super::*;
use std::sync::atomic::Ordering::Relaxed;
use timing::{ME, build, enter};

mod timing;

const THEM: PlayerId = PlayerId(1);

/// One Steward seated at (90, 90) and an empty Castle in its domain.
fn domain() -> (GameWorld, EntityId, EntityId) {
    let (mut w, town_center) = setup();
    let steward = enter(&mut w, UnitKind::Steward, town_center);
    let castle = build(&mut w, ME, BuildingKind::Castle, 120, 90);
    (w, steward, castle)
}

fn looked(w: &GameWorld, steward: EntityId) -> (usize, u64) {
    let counter = &w.economy.stewards.shelters.looked;
    let before = counter.load(Relaxed);
    let places = w.steward_places(steward);
    (places, counter.load(Relaxed) - before)
}

#[test]
fn shelters_far_from_the_domain_add_no_work() {
    let (mut w, steward, castle) = domain();
    enter(&mut w, UnitKind::Villager, castle);
    let near = looked(&w, steward);
    assert!(near.1 > 0, "the Castle is read");
    for x in 0..5 {
        for y in 0..5 {
            let at = (212 + 8 * x, 212 + 8 * y);
            let tower = build(&mut w, ME, BuildingKind::WatchTower, at.0, at.1);
            enter(&mut w, UnitKind::Villager, tower);
        }
    }
    assert_eq!(looked(&w, steward), near);
}

#[test]
fn a_garrison_that_fills_or_empties_counts_at_once() {
    let (mut w, steward, castle) = domain();
    let base = w.steward_places(steward);
    let first = enter(&mut w, UnitKind::Villager, castle);
    assert_eq!(w.steward_places(steward), base + 1);
    enter(&mut w, UnitKind::Villager, castle);
    assert_eq!(w.steward_places(steward), base + 2);
    w.issue_ungarrison(ME, castle, Some(first)).unwrap();
    assert_eq!(w.steward_places(steward), base + 1);
    w.issue_ungarrison(ME, castle, None).unwrap();
    assert_eq!(w.steward_places(steward), base);
    enter(&mut w, UnitKind::Villager, castle);
    assert_eq!(w.steward_places(steward), base + 1);
}

#[test]
fn a_captured_shelter_counts_for_its_owner_only() {
    let (mut w, steward, castle) = domain();
    build(&mut w, THEM, BuildingKind::House, 200, 40);
    let base = w.steward_places(steward);
    enter(&mut w, UnitKind::Villager, castle);
    w.transfer_buildings(ME, THEM, &[castle]);
    assert_eq!(w.steward_places(steward), base);
    w.transfer_buildings(THEM, ME, &[castle]);
    assert_eq!(w.steward_places(steward), base + 1);
}

#[test]
fn a_destroyed_shelter_counts_no_longer() {
    let (mut w, steward, castle) = domain();
    let base = w.steward_places(steward);
    enter(&mut w, UnitKind::Villager, castle);
    w.destroy_building(castle);
    assert_eq!(w.steward_places(steward), base);
}

#[test]
fn a_domain_that_moves_counts_the_shelters_round_its_new_seat() {
    let (mut w, steward, castle) = domain();
    let old_seat = w.steward_town_center(steward).unwrap();
    let new_seat = build(&mut w, ME, BuildingKind::TownCenter, 220, 220);
    let far = build(&mut w, ME, BuildingKind::Castle, 220, 200);
    enter(&mut w, UnitKind::Villager, castle);
    enter(&mut w, UnitKind::Villager, far);
    enter(&mut w, UnitKind::Villager, far);
    assert_eq!(w.steward_places(steward), 1);
    w.set_steward_town_center(steward, Some(new_seat));
    assert_eq!(w.steward_places(steward), 2);
    w.set_steward_town_center(steward, Some(old_seat));
    assert_eq!(w.steward_places(steward), 1);
}

#[test]
fn a_loaded_game_counts_the_same_places() {
    let (mut w, steward, castle) = domain();
    enter(&mut w, UnitKind::Villager, castle);
    let (restored, report) = crate::game_world::tests::snapshot_roundtrip::roundtrip(&w, world());
    assert_eq!((report.units_lost, report.buildings_lost), (0, 0));
    assert_eq!(looked(&restored, steward), looked(&w, steward));
}
