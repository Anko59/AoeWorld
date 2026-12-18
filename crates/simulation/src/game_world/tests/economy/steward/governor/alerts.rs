//! Hierarchy alerts (#2024) raised by a Governor and its town: each kind fires once for its
//! scripted cause, goes to the owner only and replays the same at any worker count.
use super::*;
use aoe_core::{AlertKind, AlertRole, AlertUrgency, HierarchyAlert};

const P1: PlayerId = PlayerId(1);

fn alerts(w: &GameWorld, player: PlayerId) -> Vec<HierarchyAlert> {
    w.hierarchy_alerts(player)
        .map(|log| log.to_vec())
        .unwrap_or_default()
}

fn kinds(w: &GameWorld, player: PlayerId) -> Vec<AlertKind> {
    alerts(w, player).iter().map(|alert| alert.kind).collect()
}

fn order_a_steward(w: &mut GameWorld, governor: EntityId, town_center: EntityId) {
    let at = w.building(town_center).unwrap().footprint.min;
    w.issue_governor_order(P0, governor, GovernorOrder::TrainSteward(at))
        .unwrap();
}

#[test]
fn a_kings_order_carried_out_is_one_report_for_its_owner_only() {
    let (mut w, town_center) = world_with_provinces([1, 2]);
    let hz = tick_hz(&w);
    let governor = governor_at(&mut w, town_center);
    assert!(alerts(&w, P0).is_empty(), "no order, no report");
    order_a_steward(&mut w, governor, town_center);
    advance(&mut w, 10 * hz);
    let log = alerts(&w, P0);
    assert_eq!(kinds(&w, P0), [AlertKind::OrderDone], "{log:?}");
    let done = &log[0];
    assert_eq!(done.urgency, AlertUrgency::Report);
    assert_eq!(done.subject, Some(governor));
    assert_eq!(done.role, Some(AlertRole::Governor));
    assert_eq!(done.place.province, Some(1));
    assert!(
        done.text.contains("Governor of province 1"),
        "{}",
        done.text
    );
    assert!(alerts(&w, P1).is_empty(), "alerts go to the owner only");
}

#[test]
fn a_refused_order_says_why_and_repeats_no_faster_than_the_debounce() {
    let (mut w, town_center) = world_with_provinces([1, 2]);
    let hz = tick_hz(&w);
    let governor = governor_at(&mut w, town_center);
    w.economy.players.get_mut(&P0).unwrap().stockpile = Default::default();
    // A second town with no Steward, which the realm cannot pay for.
    let bare = neighbour_town_center(&mut w);
    w.economy.players.get_mut(&P0).unwrap().stockpile = Default::default();
    assert_eq!(
        w.issue_train(P0, bare, UnitKind::Steward),
        Err(EconomyError::InsufficientFood)
    );
    order_a_steward(&mut w, governor, bare);
    advance(&mut w, 12 * hz);
    let log = alerts(&w, P0);
    assert_eq!(kinds(&w, P0), [AlertKind::OrderRefused], "{log:?}");
    assert_eq!(log[0].urgency, AlertUrgency::Report);
    assert!(log[0].text.contains("cannot carry out"), "{}", log[0].text);
    advance(&mut w, 30 * hz);
    let ticks: Vec<u64> = alerts(&w, P0).iter().map(|a| a.tick.0).collect();
    assert_eq!(ticks.len(), 2, "one more after the window: {ticks:?}");
    assert!(ticks[1] - ticks[0] >= 30 * u64::from(hz));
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
fn a_seated_governors_death_tells_the_province_and_the_loss() {
    let (mut w, town_center) = world_with_provinces([1, 2]);
    let governor = governor_at(&mut w, town_center);
    w.issue_ungarrison(P0, town_center, Some(governor)).unwrap();
    // Out of its building but not yet missed: the office still holds it.
    w.kill_unit(w.lookup[&governor]);
    advance(&mut w, 1);
    assert_eq!(
        kinds(&w, P0),
        [AlertKind::ManagerKilled, AlertKind::ProvinceUngoverned]
    );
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

#[test]
fn alerts_expire_with_age_and_ids_keep_rising() {
    let (mut w, town_center) = world_with_provinces([1, 2]);
    let hz = tick_hz(&w);
    let at = w.building(town_center).unwrap().footprint.min;
    w.alert_town_lost(EntityId(1), P0, at, false);
    w.alert_town_lost(EntityId(2), P0, at, false);
    assert_eq!(alerts(&w, P0).len(), 2);
    w.tick.0 += 601 * u64::from(hz);
    w.alert_town_lost(EntityId(3), P0, at, true);
    let log = alerts(&w, P0);
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!(log[0].id, 3);
}

#[test]
fn alerts_replay_identically_on_one_and_four_workers() {
    fn run(threads: usize) -> Vec<HierarchyAlert> {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let (mut w, first) = world_with_provinces([1, 51]);
                let hz = tick_hz(&w);
                let castle = castle_in_second_province(&mut w);
                let a = governor_at(&mut w, first);
                let b = governor_at(&mut w, castle);
                order_a_steward(&mut w, a, first);
                w.issue_ungarrison(P0, castle, Some(b)).unwrap();
                advance(&mut w, 15 * hz);
                w.convert_building(first, P1);
                alerts(&w, P0)
            })
    }
    let one = run(1);
    assert!(one.len() >= 3, "{one:?}");
    assert_eq!(one, run(4));
}
