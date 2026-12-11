//! Route guides (`route_scheduler/fields.rs`, #978 slice 6e).
use super::super::far_orders::{center as at, wide_world as world};
use super::*;
use crate::UnitKind;
use std::collections::BTreeMap;

#[test]
fn the_second_wait_for_a_chunk_walks_a_guide_and_an_attacker_keeps_its_search() {
    let mut w = world();
    w.prepare_navigation(&|| false).unwrap();
    let first = w
        .spawn_kind(PlayerId(0), UnitKind::Scout, at(132, 40))
        .unwrap();
    let second = w
        .spawn_kind(PlayerId(0), UnitKind::Scout, at(134, 44))
        .unwrap();
    let attacker = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(136, 48))
        .unwrap();
    let target = w
        .spawn_kind(PlayerId(1), UnitKind::Villager, at(175, 50))
        .unwrap();
    w.planning_budget = Some(1);
    w.fast_route_budget = Some(0);
    w.issue_move(first, at(170, 45)).unwrap();
    w.issue_move(second, at(180, 40)).unwrap();
    w.issue_attack(PlayerId(0), attacker, target).unwrap();
    assert!(w.combat.attackers.contains_key(&attacker));
    // Refused a search slot: waiting with no planner, as on R1.
    for id in [first, second] {
        w.clear_planner(w.lookup[&id]);
    }
    let mut waiting = BTreeMap::from([(PlayerId(0), vec![first, second, attacker])]);
    let (mut budget, mut changed) = (u32::MAX, Vec::new());
    w.serve_from_fields(&mut waiting, &mut budget, &mut changed);
    // The first wait only marks the chunk; the second is routed by a guide
    // and searches its last leg; the attacker keeps waiting for its search.
    assert_eq!(waiting[&PlayerId(0)], [first, attacker]);
    assert_eq!(changed, [second]);
    let index = w.lookup[&second];
    assert!(!w.units[index].route.is_empty());
    assert!(w.units[index].planner.is_some());
}

#[test]
fn a_unit_holding_a_search_is_answered_by_a_guide_and_one_asker_never_builds_it() {
    let mut w = world();
    w.prepare_navigation(&|| false).unwrap();
    let first = w
        .spawn_kind(PlayerId(0), UnitKind::Scout, at(132, 40))
        .unwrap();
    let second = w
        .spawn_kind(PlayerId(0), UnitKind::Scout, at(134, 44))
        .unwrap();
    w.planning_budget = Some(1);
    w.fast_route_budget = Some(0);
    w.issue_move(first, at(170, 45)).unwrap();
    w.issue_move(second, at(180, 40)).unwrap();
    // Both keep the search their order started: a guide still answers them.
    let (mut budget, mut changed) = (u32::MAX, Vec::new());
    for _ in 0..3 {
        let mut waiting = BTreeMap::from([(PlayerId(0), vec![first])]);
        w.serve_from_fields(&mut waiting, &mut budget, &mut changed);
        assert_eq!(waiting[&PlayerId(0)], [first]);
        assert!(changed.is_empty());
    }
    let mut waiting = BTreeMap::from([(PlayerId(0), vec![first, second])]);
    w.serve_from_fields(&mut waiting, &mut budget, &mut changed);
    assert_eq!(changed, [second]);
    assert!(!w.units[w.lookup[&second]].route.is_empty());
    // The guide is built; the first asker is answered on its next wait.
    let mut waiting = BTreeMap::from([(PlayerId(0), vec![first])]);
    w.serve_from_fields(&mut waiting, &mut budget, &mut changed);
    assert!(waiting.is_empty());
    assert!(!w.units[w.lookup[&first]].route.is_empty());
}

/// A world whose guide to `at(170, 45)` is built by two askers, as above: the
/// second asker builds it and is routed down it.
fn world_with_guide() -> GameWorld {
    let mut w = world();
    w.prepare_navigation(&|| false).unwrap();
    let first = w
        .spawn_kind(PlayerId(0), UnitKind::Scout, at(132, 40))
        .unwrap();
    let second = w
        .spawn_kind(PlayerId(0), UnitKind::Scout, at(134, 44))
        .unwrap();
    w.planning_budget = Some(1);
    w.fast_route_budget = Some(0);
    w.issue_move(first, at(170, 45)).unwrap();
    w.issue_move(second, at(170, 45)).unwrap();
    for id in [first, second] {
        w.clear_planner(w.lookup[&id]);
    }
    let mut waiting = BTreeMap::from([(PlayerId(0), vec![first, second])]);
    let (mut budget, mut changed) = (u32::MAX, Vec::new());
    w.serve_from_fields(&mut waiting, &mut budget, &mut changed);
    assert_eq!(changed, [second]);
    // The movers below are planned without the askers' budget limits.
    w.planning_budget = None;
    w.fast_route_budget = None;
    w
}

#[test]
fn lookahead_inside_a_guide_is_counted_and_priced() {
    // The box of the guide spans x 96..256: this mover's first leg ends at
    // x 148, inside it, so its look-ahead leg starts inside the guide.
    let mut inside = world_with_guide();
    let mover = inside
        .spawn_kind(PlayerId(0), UnitKind::Scout, at(100, 40))
        .unwrap();
    assert!(inside.issue_move(mover, at(170, 45)).unwrap());
    // The shadow descent leaves the order as issued (a destination is snapped
    // to clear ground when issued, so compare with the issued order).
    let issued = inside.movement_order(mover).unwrap().destination;
    for _ in 0..60 {
        inside.advance();
        if inside.route_metrics.route_work_lookahead > 0 {
            break;
        }
    }
    let ahead = inside.route_metrics.route_work_lookahead;
    let guided = inside.route_metrics.route_work_lookahead_guided;
    assert!(ahead > 0);
    assert!(guided > 0 && guided <= ahead, "guided {guided} of {ahead}");
    assert!(inside.route_metrics.route_guide_descent_steps > 0);
    assert_eq!(inside.movement_order(mover).unwrap().destination, issued);

    // Its first leg ends at x 68, outside the box, so the first look-ahead
    // leg starts outside it and is neither counted nor priced.
    let mut outside = world_with_guide();
    let walker = outside
        .spawn_kind(PlayerId(0), UnitKind::Scout, at(20, 40))
        .unwrap();
    assert!(outside.issue_move(walker, at(170, 45)).unwrap());
    for _ in 0..60 {
        outside.advance();
        if outside.route_metrics.route_work_lookahead > 0 {
            break;
        }
    }
    assert!(outside.route_metrics.route_work_lookahead > 0);
    assert_eq!(outside.route_metrics.route_work_lookahead_guided, 0);
    assert_eq!(outside.route_metrics.route_guide_descent_steps, 0);
}
