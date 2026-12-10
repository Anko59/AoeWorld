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
