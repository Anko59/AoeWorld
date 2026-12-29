//! `ai/tests/scaling/test_fortifications.py`, part two: refused gate sites,
//! chokepoints too narrow for the gate, and the shared land-query budget.
use std::collections::BTreeSet;

use aoe_sdk::BuildingKind;

use super::fortifications::{enemy_default, exact_sites, home, lane, manager, step};
use super::{Sent, kingdom};

use crate::tests::fake::building;
use crate::view::Tile;

#[test]
fn test_obstructed_gate_footprint_drops_the_lane_and_next_lane_is_used() {
    let mut realm = kingdom(60, 1);
    enemy_default(&mut realm);
    exact_sites(&mut realm);
    let center = home(&realm);
    let first = {
        let mut ctx = realm.ctx();
        lane(&mut ctx, center).expect("a lane")
    };
    realm
        .world
        .buildings
        .push(building(900, BuildingKind::WatchTower, first));
    // A tree blocks the first lane's gate footprint; the engine refuses it.
    let refuse = (first.0 - 2, first.1);
    realm.world.site_fn = Some(Box::new(move |_, near, _, _| {
        (near != refuse).then_some(near)
    }));
    let tape = realm.tape();
    let mut ctx = realm.ctx();
    step(&mut ctx);
    assert!(tape.orders().builds().is_empty());
    assert!(!ctx.board.fort_lanes.contains_key(&center));
    ctx.tick += 1200;
    step(&mut ctx);
    let second = ctx.board.fort_lanes[&center];
    assert_ne!(second, first);
    ctx.buildings
        .push(building(901, BuildingKind::WatchTower, second));
    ctx.tick += 1200;
    step(&mut ctx);
    let gates: Vec<Tile> = tape
        .orders()
        .builds()
        .into_iter()
        .filter(|(kind, _)| *kind == BuildingKind::StoneGate)
        .map(|(_, tile)| tile)
        .collect();
    assert_eq!(gates.first(), Some(&(second.0 - 2, second.1)), "{gates:?}");
}

#[test]
fn test_lane_choice_waits_for_land_budget_instead_of_ranking_partial_answers() {
    let mut realm = kingdom(60, 1);
    enemy_default(&mut realm);
    let center = home(&realm);
    let mut ctx = realm.ctx();
    ctx.land_query_limit = 0;
    assert_eq!(manager().lane(&mut ctx, center, &BTreeSet::new()), None);
    ctx.land_query_limit = ctx.config.land_queries_per_decision;
    assert!(manager().lane(&mut ctx, center, &BTreeSet::new()).is_some());
}
