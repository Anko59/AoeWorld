//! Hierarchy alerts (#2024) raised by a Governor and its town: each kind fires once for its
//! scripted cause, goes to the owner only and replays the same at any worker count.
use super::*;
use aoe_core::{AlertKind, AlertUrgency, HierarchyAlert};

const P1: PlayerId = PlayerId(1);

fn alerts(w: &GameWorld, player: PlayerId) -> Vec<HierarchyAlert> {
    w.hierarchy_alerts(player)
        .map(|log| log.to_vec())
        .unwrap_or_default()
}

fn kinds(w: &GameWorld, player: PlayerId) -> Vec<AlertKind> {
    alerts(w, player).iter().map(|alert| alert.kind).collect()
}

#[test]
fn a_governor_who_leaves_or_dies_leaves_its_province_ungoverned() {
    let (mut w, town_center) = world_with_provinces([1, 2]);
    let governor = governor_at(&mut w, town_center);
    w.issue_ungarrison(P0, town_center, Some(governor)).unwrap();
    advance(&mut w, 2);
    let log = alerts(&w, P0);
    assert_eq!(kinds(&w, P0), [AlertKind::ProvinceUngoverned], "{log:?}");
    assert_eq!(log[0].urgency, AlertUrgency::Important);
    assert_eq!(log[0].place.province, Some(1));
    // Killed on the map by an enemy: told once more, with where to train another.
    w.kill_unit(w.lookup[&governor]);
    let log = alerts(&w, P0);
    assert_eq!(
        kinds(&w, P0),
        [AlertKind::ProvinceUngoverned, AlertKind::ManagerKilled]
    );
    assert_eq!(log[1].urgency, AlertUrgency::Urgent);
    assert_eq!(log[1].subject, Some(governor));
    assert!(
        log[1].text.contains("Train another at a Castle"),
        "{}",
        log[1].text
    );
    assert!(alerts(&w, P1).is_empty());
}

#[test]
fn a_town_center_captured_is_an_urgent_alert_for_its_owner() {
    let (mut w, town_center) = world_with_provinces([1, 2]);
    assert!(w.convert_building(town_center, P1));
    let log = alerts(&w, P0);
    assert_eq!(kinds(&w, P0), [AlertKind::TownLost]);
    assert_eq!(log[0].urgency, AlertUrgency::Urgent);
    assert_eq!(log[0].subject, Some(town_center));
    assert!(log[0].text.contains("captured"), "{}", log[0].text);
    assert!(alerts(&w, P1).is_empty(), "the captor is not told");
}
